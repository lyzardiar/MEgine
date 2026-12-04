# subtask_ec87918b：盒形扫掠 Release 双端对账

- 候选提交 `daf9c338700694b626db5b06ee9b15d9646316a5`；清单 `tmp/shared-release-candidates/daf9c33/candidate.json` SHA-256 `b2e0b3af49cfee23f91b6d4b7086fdce6e8f6c630589dbb1a50601970f17c623`。Editor SHA-256 `813544be632ca1e13ce611e09d943f54d9a23b6f56fd29bce88a2eaebdc27a51`；Player `d2463fa690c9a343f45afd147949e1575697fb0fbb3006097941441e44b749a2`。清单内五个夹具文件哈希全部匹配。
- 证据根：`G:/work/github/MEgine/tmp/docs-artifacts/task_2736f17b/daf9c33/box-cast/`。分别复制同源 fixture 至 `editor-fixture`、`player-fixture`；未重建。
- 执行（`C=G:/work/github/MEgine/tmp/shared-release-candidates/daf9c33`，`R` 为上述证据根）：`C/me-editor.exe --nographics --verify-physics-2d-box-cast R/editor --box-cast-project R/editor-fixture`、`C/me-player.exe --nographics --verify-physics-2d-box-cast R/player --box-cast-project R/player-fixture`；两端退出码均 0。原始日志 `editor.log`、`player.log`；各自 `box-cast-2d.json` 的 SHA-256 均为 `0bdf205496020a6fba04174ae1f27617cb29fd3cff1e4afc29e947209eed8237`，字节一致。两端 frame=0、fixed_step=0、errors=[]，BC-01～05 均 passed=true。
- 实测逐项值（格式为实体、距离、中心、法线、sensor；相同值适用于两端）：
  - BC-01：90° 命中及终点均 Near wall, 4, (4,0), (-1,0), false；0° 均 Near wall, 3.5, (3.5,0), (-1,0), false；截断均 true。
  - BC-02：limit 10 和 0 均 Initial overlap, 0, (0,10), (-0.6000000238418579,-0.800000011920929), false。
  - BC-03：nearest Absolute nearest, 1, (1,20)；winner Within tolerance, 1.0000007152557373, (1.0000007152557373,20)；next Outside tolerance, 1.0000014305114746, (1.0000014305114746,20)；法线均 (-1,0)、sensor 均 false。容差链顺序满足固定脚本。
  - BC-04：own Caster, 0, (0,30), false；solid 和 layer31 Layer 31 wall, 4, (4,30), false；withSensor 和 sensorOnly Sensor, 2, (2,30), true；layer2 Layer 2 wall, 6, (6,30), false；法线均 (-1,0)。空掩码与禁用两类碰撞体均返回 null。
  - BC-05：originNaN、sizeInfinity、angleNaN、directionInfinity、limitInfinity、zeroWidth、negativeHeight、nearZeroDirection、negativeLimit、miss、stationaryMiss 均返回 null。
- 固定脚本以 1e-5 检查每个几何分量、逐项检查命中身份及 sensor；全部通过。场景名称与 stable_id 唯一映射：Caster=1、Far wall=2、Near wall=3、Initial overlap=4、Outside tolerance=5、Within tolerance=6、Absolute nearest=7、Disabled collider=8、Sensor=9、Layer 31 wall=10、Layer 2 wall=11。脚本比较查询命中句柄与按名称查找的句柄；回执不直接包含 stable_id，故映射来自固定场景而非运行时 ID 的直接回执。
- 待测项：无。未发现失败项；风险：运行时 stable_id 未直接写入回执，身份对账依赖固定场景映射及脚本句柄断言。

