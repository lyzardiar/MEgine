# Canvas Windows 读屏共享夹具

按 `docs/designs/canvas-screen-reader.md` §4 使用同一场景验证 Editor Game Play 和 Windows Player。驱动读取 `repros/sr-truth.json`。主场景的稳定实体号是夹具地址，语义请求需要在该宿主的相应快照中解析实际节点号。换场景使用无 Canvas 的 `scenes/Empty.mscene.ron`。

## 双端驱动约定

- `version` 为输入格式版本。每个 `cases` 项按 `hosts` 在独立会话中载入 `scene`，使用 `view` 并取得游戏输入资格，随后按顺序执行 `steps`。初始视口、裁剪、四个控件和回调回显均由场景创建。
- 每步为一个逻辑帧，`ops` 按数组顺序进入宿主正常的输入和语义入口。回放时维护按住状态，下一步的 `up` 释放上一帧的输入。键位、手柄按钮和基准鼠标点取 `confirm_inputs`。同一步的请求派发和松键保留顺序，统一在帧末读取事件和快照。指针坐标与滚轮位置采用内容逻辑坐标，由驱动转到宿主输入坐标。
- `target`、`canvas`、`panel` 及组件里的 `group` 使用场景稳定实体号。`patch` 写入运行时组件，`set_active` 更新实体活动状态，`set_modal` 设置 `ScriptCanvasState.modal`。`sync_mask_assets` 走实际遮罩资源同步，`set_mask_binding_missing` 将 GUID 清空并将路径换成不存在的 PNG，保留遮罩开启。卷动走正常滚轮处理。
- `semantic_action.request` 在当前用例内映射到请求标识，同名表示重投原请求。`save_nodes` 同时保存语义节点号及会话和视口守卫。`node_from` 使用保存的节点号，`use_saved_guard` 同时使用保存的守卫以模拟迟到请求。未提供引用时使用当前快照。非有限数值通过 `nonfinite` 标记在驱动边界构造实际浮点值。
- `set_view` 保持逻辑尺寸，更新 DPR、客户区屏幕原点和内容区相对客户区偏移。期望 `bounds` 为已裁剪的屏幕物理像素 `[x,y,w,h]`，即逻辑位置乘 DPR 后加两级物理原点，尺寸只乘 DPR。浮点坐标比较允许 0.001 px 的投影舍入误差。`node_ids_equal` 要求同会话的节点号保持。
- `expect.tree` 是完整 Canvas 控件节点列表及阅读顺序，字段按提供值断言。`nodes` 对指定节点做字段断言，`absent` 要求节点不存在。`focus` 和 `focus_state` 取实际 Canvas 游戏焦点。`game_focus_published` 检查宿主发布，`no_game_actions` 要求游戏子树撤下动作。`committed` 检查运行态提交值，`composing` 检查实际组合状态。编辑器专属字段取宿主捕获、选择和命令派发状态。
- `events` 是本帧实际收到的 Canvas 回调序列，空数组要求零点击、值变和提交。来自游戏事件通道的 `click` 包含累计点击次数，`value_changed`、`submit` 包含对应值。`echoes` 额外检查场景绑定写入的文本，键为回显实体号。`semantic_dispatches` 按本步语义操作顺序断言是否实际派发到共用确认通道。顺读只遍历快照，不能触发确认。
- `private_text_ref` 在驱动内解析为输入，用完销毁。`private_probe` 要求密码节点保持 `PasswordInput` 和 `is_password`，无文本值、范围、选区或长度属性，且无 `SetValue`。检查原始树和差分、动作入队与回执、日志及序列化输出，覆盖明文、组合串、动作载荷和对应掩码；变更密码长度后公开属性仍不得反映长度。探针失败只记录步骤及命中类别。
- `set_window_focus`、`acquire_game_input`、`release_game_input`、`refresh_viewport`、`open_scene`、`set_game_state` 和编辑器外壳操作接真实宿主状态。驱动按宿主自身方式重取 Game 输入资格。`refresh_viewport` 使旧视图失效并重建同样尺寸的内容视图。使用隔离项目运行带 Save 操作的用例，每步回执按用例和步骤 ID 对齐。

侧车固定 GUID。遮罩源的 32×32 Sprite 中央 16×16 为透明孔，实体 33 完全落在孔中，实体 34 完全落在不透明边带内。主场景默认关闭遮罩与模态分支，避免它们干扰四个基准控件的顺序与首焦。
