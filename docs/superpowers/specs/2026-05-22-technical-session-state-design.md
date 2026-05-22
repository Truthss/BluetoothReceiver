# Technical Session State Design

## 背景

当前原型在主界面显示 `State: Needs Pairing`。这个状态并不表示
Windows 系统中没有任何已配对蓝牙设备，而是表示应用通过
`AudioPlaybackConnection::GetDeviceSelector()` 没有发现可用于远程音频播放
场景的已配对候选设备。

这种表达会误导用户：机器上可能已经配对了多台设备，但这些设备可能不是
Windows remote audio playback 场景的候选设备，或者当前不可见。此时显示
`Needs Pairing` 会让用户错误地认为系统配对状态本身有问题。

## 目标

- 让 `State:` 使用技术状态导向，准确表达当前阻塞原因。
- 区分蓝牙关闭、无兼容候选设备、环境不支持和可连接状态。
- 保持现有探测架构：WinRT 层收集事实，probe 层负责状态映射。
- 不引入应用内配对流程，继续依赖 Windows 系统设置完成配对。

## 非目标

- 不实现新的蓝牙配对 UI。
- 不枚举 Windows 全局所有已配对蓝牙设备作为可连接设备。
- 不改变 remote audio playback session 的打开方式。
- 不引入第三方驱动或硬件特定逻辑。

## 推荐方案

将 `SessionState::NeedsPairing` 拆分为更精确的技术状态：

```rust
pub enum SessionState {
    Unsupported,
    BluetoothDisabled,
    NoCompatibleDevice,
    Ready,
    Connecting,
    Streaming,
    RecoverableError,
    TerminalError,
}
```

状态含义如下：

- `Unsupported`：Windows 版本太旧、蓝牙适配器缺失，或
  `AudioPlaybackConnection` API 在当前运行模式不可用。
- `BluetoothDisabled`：检测到蓝牙适配器，但 radio state 不是 `On`。
- `NoCompatibleDevice`：基础能力满足，但未发现可用于 remote audio playback
  的已配对候选设备。
- `Ready`：至少发现一个可连接的已配对候选设备。
- `Connecting`：已选择候选设备，正在打开 audio playback session。
- `Streaming`：audio playback session 已打开。
- `RecoverableError`：保留给后续需要显式错误态的可恢复失败。
- `TerminalError`：保留给后续需要显式错误态的不可恢复失败。

## Probe 映射

`evaluate_probe_inputs()` 继续作为状态映射中心。建议映射规则：

```text
windows_build_supported == false       -> Unsupported
bluetooth_adapter_present == false     -> Unsupported
audio_api_available == false           -> Unsupported
bluetooth_enabled == false             -> BluetoothDisabled
candidate_count == 0                   -> NoCompatibleDevice
candidate_count > 0                    -> Ready
```

`candidate_count` 的语义应保持为“remote audio playback selector 返回的已配对
候选设备数量”，而不是 Windows 全局已配对蓝牙设备数量。相关文案应显式使用
`compatible` 或 `audio`，避免把普通蓝牙配对设备误认为可连接候选。

## UI 文案

主界面 `State:` 使用技术状态标签：

```text
Unsupported
Bluetooth Disabled
No Compatible Device
Ready
Connecting
Streaming
Recoverable Error
Terminal Error
```

诊断信息保留更具体的兼容性原因：

- 蓝牙关闭：`Bluetooth adapter is present but disabled.`
- 无候选设备：`No compatible paired Bluetooth audio device found.`

这能明确告诉用户：已配对设备存在不代表本应用已经找到可用于远程音频播放的候选
设备。

## Session 行为

`PrototypeSession::fallback_state_from_devices()` 应改为基于候选设备列表返回：

```text
存在 paired candidate -> Ready
不存在 paired candidate -> NoCompatibleDevice
```

连接失败、session 断开、session 状态检查失败后，仍回到基于当前候选设备列表推导
出的状态：

```text
候选设备仍存在 -> Ready
候选设备不存在 -> NoCompatibleDevice
```

这样可以避免断开后回到误导性的 `Needs Pairing`。

## 错误处理与兼容性

`CompatibilityIssue::BluetoothDisabled` 继续表示蓝牙关闭，但不再映射为
`NeedsPairing`。`CompatibilityIssue::NoCandidateDevices` 的 message 建议改为
`No compatible paired Bluetooth audio device found.`。

如果后续需要展示“普通已配对设备存在但不兼容”的差异，应新增独立的全局蓝牙设备
枚举能力；当前设计不做该扩展，因为它不影响 remote audio playback 的可连接候选
判断。

## 测试设计

最小测试覆盖：

- `probe_marks_bluetooth_disabled_when_radio_off`
- `probe_marks_no_compatible_device_when_candidate_count_is_zero`
- `probe_marks_ready_when_candidate_count_is_positive`
- `session_falls_back_to_no_compatible_device_without_paired_candidates`
- `domain_state_labels_are_precise`
- `control_refresh_surfaces_new_state`

现有包含 `NeedsPairing` 的测试需要改名并更新期望值。该变更属于状态语义修正，
使用 `cargo test` 即可完成回归验证。

## 验收标准

- 主界面不再用 `Needs Pairing` 表示蓝牙关闭。
- 主界面不再用 `Needs Pairing` 表示未发现 remote audio playback 候选设备。
- 当机器有已配对蓝牙设备但没有兼容音频候选时，显示
  `State: No Compatible Device`。
- 当蓝牙适配器存在但关闭时，显示 `State: Bluetooth Disabled`。
- 现有 probe、session、control 测试更新后通过。
