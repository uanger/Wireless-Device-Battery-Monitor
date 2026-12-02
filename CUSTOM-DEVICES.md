# 定制构建说明：为三台国产三模外设增加电量显示

> [!IMPORTANT]
> **这是 BatteryHub v2.3.1 的个人定制构建，不是官方版本**，与上游作者
> [ferloom](https://github.com/ferloom/Wireless-Device-Battery-Monitor) 无关。
> 建立这个 fork 的唯一原因，是同一台电脑上有三台上游尚未支持的设备。
> 上游项目为 GPL-3.0，本 fork 沿用同一许可证。
>
> **只增加了只读的设备驱动**：没有改动界面、设置、更新逻辑，也没有向设备写入任何配置
> （DPI、灯效、按键映射、回报率等一律不动）。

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
| 前行者 EWEADN A5 Ultra（三模鼠标） | `258A:0138` | `src/drivers/sinowealth.rs` 的 PID 表增加 `0x0138` | 复用 SinoWealth **只读**查询 `05 80` / `05 90` | 同族 `258A:002F`（BatteryTray 协议）与 `258A:01BB`（迈丛 G98 Pro）已在上游支持表内 | ❌ **未生效**：接收器在线，但没有被登记为已知设备，未显示。需抓帧确认集合形状与命令 |

**验证证据**（不是只看图标）：安装后程序首次运行即写入
`%LOCALAPPDATA%\BatteryHub\Taskbar\History.bin`（`BHH2` 格式）和注册表
`HKCU\Software\BatteryHub\Taskbar\{Known,Order,Seen}`：

- `Known` 只有两条：`aula:05AC:024F`（2.4G wireless keyboard）与
  `ajazz:aj159-nlp`（AJAZZ AJ159 NLP）；
- `History.bin` 中各有一条真实采样点，电量字节分别为 `0x46` = 70 与 `0x39` = 57
  （`history::record` 只接受 0–100 的合法读数，未知值 `-1` 不会被写入）。

也就是说：**不只是识别到设备，电量数值确实读出来了**。第三台 `258A:0138` 没有出现在
`Known` 里，说明它的 SinoWealth 推测未通过，需要下一步抓帧。

## 安全性

- 三条路径全部是 HID 只读：一个 output/get 查询或纯 `read()` 监听，没有任何 set/写入命令。
- 每个驱动先按 VID:PID + vendor collection 的 page/usage/报告长度精确过滤，形状不匹配就跳过，
  不会向无关设备发帧；已由其他驱动认领的设备也会被 `is_claimed` 跳过。
- 查询无应答时沿用框架自带的退避与 30 分钟 grace（`grace_sec: 1800`），不会反复骚扰设备。
- 星闪接收器恒定回传充电状态 1，因此该驱动刻意忽略 charging 标志，只显示百分比。

## 安装与回退

1. 运行 `BatteryHub-Taskbar-Setup.exe` → 版本号仍是 2.3.1，点 **Reinstall / 重新安装**；
   设置与历史记录保留。
2. 装完程序自行重启，右键灰色电池图标 → **刷新设备**。
3. 星闪那台若走推送路径，要等下一个约 30 s 的状态包才出数，头半分钟别急。

**回退**：直接运行[官方 v2.3.1 安装包](https://github.com/ferloom/Wireless-Device-Battery-Monitor/releases/latest)
覆盖即可；本 fork 不提供自动更新，也不会干扰官方版本。删除本 fork 仓库不影响本机已装程序。

## 构建方式

本机没有 Rust / MSVC / Windows SDK，因此全部通过本 fork 的 GitHub Actions 编译：

- 为了让新 fork 的 Actions 能运行，`.github/workflows/ci.yml` 增加了 `workflow_dispatch`
  手动触发入口（这是唯一一处非驱动改动）。
- CI run `46849984422`：**616 个单元测试全部通过**，产出 `BatteryHub-Taskbar-Setup.exe`。
- 产物：4,680,704 字节，SHA256
  `541FBB52827347CB6E2B44D85ACAA1C3BAE4087411FEED9949BB7C1548B9DE22`。
- 一个上游坑：项目有 i18n 校验测试，驱动里的 `via` 字符串必须已登记在翻译表中；
  新增驱动因此使用现成的 `"2.4 GHz receiver"`，而不是另写 `"NearLink receiver"`。

## 排错与继续推进

```
batteryhub-taskbar.exe --report                 # 完整设备清单（帮助 → 请求支持某个设备... → 复制完整报告）
batteryhub-taskbar.exe --listen 258A:0138       # 抓 A5 Ultra 接收器的 HID 帧
batteryhub-taskbar.exe --listen 7768:6425       # 抓星闪接收器的自发状态帧
```

`--listen` 弹窗确认后，一直动一动鼠标、插拔一下充电线，看接收器自发上报什么；
把抓到的帧贴出来即可据此修正解析。**给上游提 device request 时，一份 `--listen` 抓包
比任何描述都有用**——作者只添加「有文档、真机验证过」的协议。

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

3) 258A:0138 "Wireless Mouse" - EWEADN A5 Ultra.
   Tried the SinoWealth 05 80 / 05 90 read used for the supported 258A:002F.
   NOT WORKING yet - device stays online but is not registered. A --listen capture
   is needed to find the right collection/command. Happy to provide one.

All three patches are strictly read-only. Full --report and --listen captures available.
```
