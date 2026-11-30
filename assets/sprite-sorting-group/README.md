# Sprite Sorting Group 验收夹具

S1～S6 提供八个独立场景。S2 保存局部排序与根级逃逸两种状态。S3 分别提供散图／图集交错和瓦片混排。S7 使用 MSCENE18 原写入器样本、仓库内已冻结的历史归档及既有 Sprite、Tilemap 和 Canvas 场景。

从固定候选的仓库根目录运行，候选目录中应有同次构建的三个可执行文件。脚本使用 Pillow 读取 RGBA，保留每条命令、退出码、可执行文件哈希和逐项结果。

~~~powershell
python scripts/verify-sprite-sorting-group.py --fixture-only
python scripts/verify-sprite-sorting-group.py --binary-dir target/release --baseline-player <合入前的-me-player.exe>
~~~

Editor 单端入口可独立运行。输出目录应为新目录，以便每轮报告能对应同一份项目和图集。

~~~powershell
$out = 'tmp/docs-artifacts/testing-batches/sprite-sorting-group'
.\target\release\me-editor.exe --nographics --verify-sprite-sorting-group "$out/editor"
.\target\release\me-cli.exe cook "$out/editor/project" --clean
.\target\release\me-player.exe --project "$out/editor/project" --scene assets/sprite-sorting-group/scenes/S1_CrossLayer.mscene.ron --width 1280 --height 720 --frames 0 --headless-capture "$out/player-s1.png"
~~~

脚本固定使用 1280×720 和 1024×768。S5 的初态与保存重开项目各自保留原场景 GUID。缺页试验在单独项目中删除该图集的第 0 页。跨页试验在临时项目中生成 126 个独立纹理，将三条可见精灵的绑定页固定在 0 → 1 → 0。S6 单独比较第 0 帧和第 1 帧。

双端脚本返回 0 表示所有走查通过，1 表示有失败，2 表示有未执行项。历史基线或归档缺失会在收据中列出。批次证据写入 tmp/docs-artifacts/testing-batches/sprite-sorting-group/ 下的独立运行目录。
