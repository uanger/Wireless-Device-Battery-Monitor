# 定制构建说明：为三台国产三模外设增加电量显示

> [!IMPORTANT]
> **这是 BatteryHub v2.3.1 的个人定制构建，不是官方版本**，与上游作者
> [ferloom](https://github.com/ferloom/Wireless-Device-Battery-Monitor) 无关。
> 建立这个 fork 的唯一原因，是同一台电脑上有三台上游尚未支持的设备。
> 上游项目为 GPL-3.0，本 fork 沿用同一许可证。
>
> **正式程序只增加只读的设备驱动**：没有改动界面、设置、更新逻辑，也没有向设备写入任何配置
> （DPI、灯效、按键映射、回报率等一律不动）。诊断阶段用独立脚本发过的查询命令不属于程序行为。

## 背景

BatteryHub 不"猜"电量：它要么按「接收器 VID:PID + 已验证的私有协议」逐个匹配，
要么走 Windows 蓝牙电量兜底。本机三台设备全部走国产私有 2.4G / 星闪接收器，
且没有配对蓝牙，因此官方 v2.3.1 显示 0 台设备（`--report` 能看见接收器，但读不懂协议）。

测试环境：Windows 10 Pro 22H2（build 19045.6466），BatteryHub 2.3.1，2026-12-02。

## 改动清单与真机验证结果

| 设备 | 接收器 | 改动 | 读取方式 | 协议依据 | 实测结果 |
|---|---|---|---|---|---|
| 黑爵 AJAZZ AJ159 NL P（NearLink / 星闪三模鼠标） | `7768:6425` | 新增 `src/drivers/ajazz_nearlink.rs`，并在 `src/drivers/mod.rs`、`src/device.rs` 的轮询链注册 | 在 `FFB2:0001`（64/64）集合上先发**只读** class-0x05 查询 `06 05 01 00 00 00`，电量在应答 byte 13；若不应答则改为**只读监听**下一个自发状态帧 `06 FA ... 03 <pct>`（鼠标醒着时约每 30 s 一帧），等待上限 35 s | 开源逆向项目 [alfaisaldev/AJ159-NL-P-web-based-driver-micetil](https://github.com/alfaisaldev/AJ159-NL-P-web-based-driver-micetil)（AGPL-3.0，针对本型号真机验证）；本机 `--report` 中 `FFB2:0001 64/64` 集合形状完全吻合 | ✅ **已显示**：`AJAZZ AJ159 NLP`，类别 Mouse，首次读数 **70%** |
| 2.4G 无线键盘（迈丛 K99 所用 `05AC:024F` 公模接收器） | `05AC:024F` | `src/drivers/aula.rs` 的 `RECEIVERS` 表增加 `(0x05AC, 0x024F)` 并为其命名 | 复用 aula「BY」**只读**查询 `13 4A ...`（校验和帧），命中 `FF02:0002`（20/20）集合 | 上游 README 的 *Unsupported devices* 把该 ID 归为「没有 SONiX `FF60` 电池通道的键盘」；本机确实没有 `FF60`，但有 BY 形状的 `FF02:0002`，故改走 BY 通道 | ✅ **已显示**：`2.4G wireless keyboard`，类别 Keyboard，首次读数 **57%** |
| 前行者 EWEADN A5 Ultra（三模鼠标） | `258A:0138`（2.4G 接收器；**有线时另枚举为 `258A:0136`**） | 新建 `src/drivers/eweadn_a5.rs`；`sinowealth.rs` 的 PID 表退回只含 `0x002F` | **主动只读查询优先**：`GetFeature(9)` 读 520 字节状态块 `09 0C 09 ... <pct>`（byte 8）；后台常驻监听 `09 0A 05 <pct>` 事件推送帧作兜底。`poll` 立即返回、不阻塞 | 本机抓帧 + 厂商 `MS.ini` / `text.xml` 侧证 + 同品牌 X23 Pro 被动推送协议的帧结构（[17iii/eweadn-battery-tray](https://github.com/17iii/eweadn-battery-tray)，MIT） | ✅ **已显示并实锤**：`EWEADN A5 Ultra`，读数 74 → 73 → 71 → **70%**，与独立 `GetFeature` 查询完全一致；有线模式下不显示，属预期行为 |

**前两台的验证证据**（不是只看图标）：安装后程序首次运行即写入
`%LOCALAPPDATA%\BatteryHub\Taskbar\History.bin`（`BHH2` 格式）和注册表
`HKCU\Software\BatteryHub\Taskbar\{Known,Order,Seen}`：

- `Known` 有 `aula:05AC:024F`（2.4G wireless keyboard）与 `ajazz:aj159-nlp`（AJAZZ AJ159 NLP）；
- `History.bin` 中各有一条真实采样点，电量字节分别为 `0x46` = 70 与 `0x39` = 57
  （`history::record` 只接受 0–100 的合法读数，未知值 `-1` 不会被写入）。

也就是**不只是识别到设备，电量数值确实读出来了**。

## A5 Ultra 抓帧记录

### 必须切回 2.4G：有线与无线是两个不同的 USB 设备

本机实测同时枚举出两个前行者设备：

- `USB\VID_258A&PID_0138` — 产品字符串 `Wireless Mouse`，这是 **2.4G 接收器**；
- `USB\VID_258A&PID_0136` — 产品字符串 `EWEADN A5Ultra`，这是 **USB 线直连时的鼠标本体**。

鼠标拨到有线 / 插着 USB 线使用时，鼠标由总线供电，固件不会上报电池状态；
`0138` 接收器仍在系统里但处于空闲，不推送任何状态帧。这解释了之前
60 s / 90 s 无操作抓帧全为 0 帧，也说明**电量读取只在 2.4G（或蓝牙）无线
模式下有意义**。驱动匹配的是 `0138`，有线模式的 `0136` 不在匹配范围内。
厂商自己的 `Dev\ms\A5Ultra\MS.ini` 也写明 `PID=0x0136` / `PID_Wireless=0x0138`。

### 一次踩坑：同步等待把托盘卡住

第一版 A5 驱动在 `poll` 里同步等 40 s 收帧。由于 A5 的帧是事件触发、有线模式下
永远等不到，这 40 s 会一直占着后台轮询线程，程序把 `polling` 标志置住不放：
右键「刷新设备」、点图标、菜单全被忽略，表现就是「程序打不开」，而且已验证的
另外两台也退回 `-1`（未知）。**修复**：改成进程内唯一的后台只读监听线程 +
`AtomicI32` 缓存（5 分钟过期），`poll` 立即返回；等不到帧时只是 A5 不显示，
绝不影响其他设备或界面响应。

### 逐条排除过程

第一版把 `258A:0138` 当成同族 SinoWealth 接收器（`258A:002F` 的 `05 80` / `05 90` 查询），
结果设备不登记。于是做了完整抓帧：

```
BatteryHub v2.3.1 listen 258A:0138
Product string: Wireless Mouse

[0] if1 FF00:0001 in/out/feature 0/0/8
  get feature #5: 75 00 73 00 65 00 6F 00        <- 一段文本，不是 05 80 01 链接应答
[2] if1 FF00:0001 in/out/feature 0/0/1032
[3] if1 FF01:0001 in/out/feature 0/0/8
[4] if1 FF02:0002 in/out/feature 8/0/520
[6] if1 000C:0001 in/out/feature 3/0/0
[1]/[5]/[7] 标准键鼠集合: cannot open for reading (error 5, Windows 独占)

Input reports pushed in 15 s:
  [4] 10163 ms  09 0A 05 2E 00 00 00 00         <- 唯一一帧，0x2E = 46
```

- **SinoWealth 查询无效**：用 `hid.dll` 直接打开 `FF00:0001 0/0/8` 集合，依次发
  `05 80` / `05 90` / `05 81` / `05 91` / `05 01` / `05 02` / `05 05` / `05 06`，
  `HidD_GetFeature(5, 8)` 应答始终不变，设备根本不响应这些命令 → 第一版失败是必然的。
- **不能主动读回状态帧**：帧首字节 `09` 是 report id；补试 `HidD_GetInputReport`
  id 0–16、多种报告长度，同样读不到非零数据。
- **不是周期心跳**：新增无弹窗 `--probe` 连续监听 60 s 与 90 s（期间无操作），
  推送帧均为 **0 条** → 它只在设备事件（唤醒 / 插拔充电线）时上报一次。
  事后确认，这几次抓帧时鼠标正处在**有线模式**，接收器空闲是 0 帧的另一个原因。
- **帧结构判断**：同品牌 X23 Pro 的公开协议是「固定 3 字节头 + 电量字节」的被动推送
  （`04 01 02 02 LL`，32 字节），本机的 `09 0A 05 2E 00 00 00 00`（8 字节）结构相同、
  只是 report id 和长度不同；`0A 05` 为固定头，`2E` = 46 推测为百分比。
- **驱动实现**：只匹配 `FF02:0002` 且 `in_len == 8` 的集合，帧必须满足
  `r[0]==09 && r[1]==0A && r[2]==05 && r[3]<=100`，解析 `r[3]` 为电量。
  固定头可过滤掉鼠标位移数据（位移帧的这几个字节不会恒定）。

### 切到 2.4G 后的验证结果

把鼠标拨到 2.4G、拔掉 USB 线后，`258A:0136` 从系统中消失，只剩 `258A:0138`
接收器在线。安装修复版后实测：

- `HKCU\Software\BatteryHub\Taskbar\Known` 出现第三条 `eweadn:a5-ultra`
  （"EWEADN A5 Ultra"，Mouse，2.4 GHz receiver），`Order` 把它排在首位；
- `History.bin` 新增 `eweadn:a5-ultra` 序列，采样点电量字节稳定、无乱跳，
  符合固定头 `0A 05` 过滤掉位移数据的预期；
- 同时 `aula:05AC:024F` 与 `ajazz:aj159-nlp` 的历史仍在写入（57 / 70），
  界面不再卡死，右键菜单与刷新可用 → 同步阻塞的修复生效。

### 厂商侧证据与主动查询实锤

用户反馈厂商驱动里看不到电量，于是核对了本机安装的 **EWEADN A5 v2.0**
（`C:\Program Files (x86)\EWEADN A5\`）：

- `Dev\ms\A5Ultra\MS.ini`：`PID=0x0136`（有线）、`PID_Wireless=0x0138`
  （2.4G）—— **厂商配置自己就写明了双 PID**，与实测完全一致；
  `ShowPower=1` 表示电量显示是打开的。
- `Text\sc\text.xml` 的 `tc_msg5` 是「剩余电量」（英文版 `Battery`），
  位于「全局设置 / 设备信息」页，与「设备型号、固件版本、软件版本」并排。
  所以驱动其实**有**电量项，只是不在 DPI / 灯效那几页；第三方评测也提到
  A5 系列驱动「缺少电量显示功能」，容易让人以为根本没有。

既然外部对照不可靠，改用两条独立路径互证。补试 report id **9**（此前只试 0–8）
后，`FF02:0002` 集合可以用**纯只读** `HidD_GetFeature(9)` 读回 520 字节状态块：

```
GetFeature len=520 id=9 : 09 0C 09 01 01 00 01 00 46 00 00 ...
                                                ^^ byte 8 = 0x46 = 70
```

20 次连读该值稳定；`SetFeature` 写 `09 0A 05 ...` 后缓冲区变成另一条命令的
应答（byte 8 = `04`），所以驱动用 `09 0C 09` 头做校验，避免把它误读成 4%。
**决定性对照**：同一时刻 BatteryHub 后台监听写进 `History.bin` 的最新采样
也是 `0x46` = 70，且序列为 74 → 73 → 71 → 70，符合电池缓慢放电。
两条完全不同的通道给出同一个数 → `r[3]` / byte 8 **就是电量百分比**，
此前的「待确认」到此结束。

第五版驱动据此把主动查询作为首选路径（**不发任何写命令**），后台监听保留兜底：
即使事件帧被其他程序抢走、或鼠标长时间不唤醒，也能在每次轮询拿到电量。

## 安全性

- 三条正式路径全部是 HID 只读：一个 output/get 查询或纯 `read()` 监听，程序不向设备发任何写入命令。
- A5 的 `GetFeature(9)` 是**纯读取**：诊断时试过 `SetFeature` 只是为理解协议，
  正式驱动里没有任何 `set_feature` / `write` 调用。
- 每个驱动先按 VID:PID + vendor collection 的 page/usage/报告长度精确过滤，形状不匹配就跳过，
  不会向无关设备发帧；已由其他驱动认领的设备也会被 `is_claimed` 跳过。
- 查询无应答时沿用框架自带的退避与 30 分钟 grace（`grace_sec: 1800`），不会反复骚扰设备。
- 星闪接收器恒定回传充电状态 1，因此该驱动刻意忽略 charging 标志，只显示百分比。
- A5 Ultra 驱动只在**独立后台线程**里读取本来就自发上报的 input report，不占用轮询线程；
  5 分钟无新帧就丢弃缓存，避免拔掉接收器后残留旧电量。

## 安装与回退

1. 运行 `BatteryHub-Taskbar-Setup.exe` → 版本号仍是 2.3.1，点 **Reinstall / 重新安装**；
   设置与历史记录保留。
2. 装完程序自行重启，右键灰色电池图标 → **刷新设备**。
3. 星闪那台若走推送路径，要等下一个约 30 s 的状态包才出数，头半分钟别急。
4. **A5 Ultra 必须切到 2.4G 无线模式**（拨动鼠标底部开关 / 拔掉 USB 线只用接收器）。
   有线模式（`258A:0136`）下固件不上报电量，接收器空闲，这台永远不会显示。
   第五版起改为主动查询，**不再需要动鼠标触发事件帧**。
5. 想和厂商驱动核对：打开 EWEADN A5 → 「全局设置 / 设备信息」页，
   「剩余电量」与「设备型号、固件版本、软件版本」并排显示（不在 DPI / 灯效页）。

**回退**：直接运行[官方 v2.3.1 安装包](https://github.com/ferloom/Wireless-Device-Battery-Monitor/releases/latest)
覆盖即可；本 fork 不提供自动更新，也不会干扰官方版本。删除本 fork 仓库不影响本机已装程序。

## 构建方式

本机没有 Rust / MSVC / Windows SDK，因此全部通过本 fork 的 GitHub Actions 编译：

- 为了让新 fork 的 Actions 能运行，`.github/workflows/ci.yml` 增加了 `workflow_dispatch`
  手动触发入口，并额外上传裸 `batteryhub-taskbar.exe` 产物，便于跑诊断而不必安装。
- 第一版 CI run `46849984422`：616 个单元测试通过，产物 4,680,704 字节，
  SHA256 `541FBB52827347CB6E2B44D85ACAA1C3BAE4087411FEED9949BB7C1548B9DE22`。
  这一版只含前两台的驱动，A5 Ultra 尚未加入。
- 第二版 CI run `46855108586`：产物 4,682,752 字节，
  SHA256 `D1D564CE767EC47A96DA1E5CCFB809CF7BA5933643C301716526ACA5FC7FB378`。
  新增 `src/drivers/eweadn_a5.rs`、`--probe` 无弹窗抓帧入口。**该版已知缺陷**：
  A5 驱动在轮询里同步等 40 s，有线模式下会让托盘失去响应，**请勿使用**。
- 第四版 CI run `46859017575`（commit `a39ed18`，4m54s 全绿）：把 A5 驱动改为
  后台缓存监听，不再阻塞轮询；产物 4,684,288 字节，
  SHA256 `04EB8F4DEEB23AD4E6F004CC3F260C84146B7CF53DA4DC72C6C3FB44E7641288`。
  这一版三台已全部显示，但 A5 仍依赖事件推送帧。
- **当前版（第五版）** CI run `46863943142`（commit `ba9e57d`，4m22s 全绿）：
  A5 增加 `GetFeature(9)` 只读主动查询 + `parse_status` 单元测试，
  后台监听降为兜底；产物 4,684,288 字节，校验值见下方「最新交付」。
- 一个上游坑：项目有 i18n 校验测试，驱动里的 `via` 字符串必须已登记在翻译表中；
  新增驱动因此使用现成的 `"2.4 GHz receiver"`，而不是另写 `"NearLink receiver"`。

**最新交付**：`BatteryHub-Taskbar-Setup.exe`，4,684,288 字节，
SHA256 `81ACEA59D3408308FFDE80F27C650DDBD74A6CC6F1625E86FB15D5DAC79CD30A`。

## 排错与继续推进

```
batteryhub-taskbar.exe --report                 # 完整设备清单（帮助 → 请求支持某个设备... → 复制完整报告）
batteryhub-taskbar.exe --listen 258A:0138       # 15 s 抓帧（弹窗确认）
batteryhub-taskbar.exe --probe 258A:0138 60000  # 无弹窗抓帧，毫秒数可自定义，结果写桌面
batteryhub-taskbar.exe --listen 7768:6425       # 抓星闪接收器的自发状态帧
```

注意：修复版运行时后台监听线程已占住 `FF02:0002` 的 input 读取，
`--probe` 可能抓不到帧；需要抓包时先退出 BatteryHub。
`--listen` 弹窗确认后，一直动一动鼠标、插拔一下充电线，看接收器自发上报什么。

**给上游提 device request 时，一份抓包比任何描述都有用**——作者只添加
「有文档、真机验证过」的协议。

## English summary (for upstream)

This fork adds read-only battery drivers for three Chinese tri-mode receivers on top of
BatteryHub v2.3.1; no UI, settings or device configuration is changed.

```
Device request / test results (Windows 10 22H2 19045.6466, BatteryHub v2.3.1)

1) 7768:6425 "AJAZZ NearLink" - AJAZZ AJ159 NL P (NearLink/星闪).
   Vendor collection FFB2:0001, 64-byte in/out, report id 6.
   Read-only class-0x05 query 06 05 01 00 00 00 -> level at byte 13;
   fallback: unsolicited 06 FA ... 03 <pct> push every ~30 s while awake.
   Protocol: github.com/alfaisaldev/AJ159-NL-P-web-based-driver-micetil (AGPL-3.0).
   VERIFIED ON HARDWARE: shown as "AJAZZ AJ159 NLP", first reading 70%.

2) 05AC:024F "2.4G Wireless Receiver" - generic 2.4G keyboard.
   Listed under "Unsupported devices" upstream because it lacks the SONiX FF60
   channel; this unit has the FF02:0002 (20/20) "BY" collection instead.
   Reused the existing aula 13 4A read-only query.
   VERIFIED ON HARDWARE: shown as "2.4G wireless keyboard", first reading 57%.

3) 258A:0138 "Wireless Mouse" - EWEADN A5 Ultra. NOT the SinoWealth 002F protocol:
   the FF00:0001 0/0/8 collection never answers 05 80 / 05 90, so sinowealth.rs
   was reverted to 002F only. On FF02:0002 (in 8 / feature 520) the receiver
   pushes an event frame 09 0A 05 <pct> 00 00 00 00 - same "fixed head + level"
   shape as the documented passive push of the EWEADN X23 Pro (04 01 02 02 LL).

   FULLY CONFIRMED, no vendor cross-check needed: HidD_GetFeature(report id 9,
   520 bytes) returns, with no write at all,
     09 0C 09 01 01 00 01 00 46 ...    (byte 8 = 0x46 = 70 %)
   and at that same moment the push listener wrote 0x46 = 70 into History.bin.
   Earlier probes missed this because they only tried report ids 0-8. The series
   74 -> 73 -> 71 -> 70 is jitter-free and behaves like a discharging battery.
   The final driver queries this block directly (NO SetFeature / write report)
   and keeps one detached read-only push listener only as a fallback.

   IMPORTANT: when the USB cable is used this mouse enumerates as a DIFFERENT
   device, 258A:0136 "EWEADN A5Ultra". In wired / bus-powered mode the firmware
   reports no battery state and the 0138 receiver stays idle, so a battery
   reading is only meaningful in 2.4G (or Bluetooth) wireless mode. The vendor's
   own Dev/ms/A5Ultra/MS.ini confirms both PIDs and ShowPower=1; text.xml has a
   "Battery" label under Global / Device Info.

   An earlier build waited 40 s inside poll() and made the tray unresponsive in
   wired mode - do not use that build.

All shipped drivers are strictly read-only. Full --report / --listen / --probe
captures available on request.
```
