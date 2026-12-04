# Sprite 换装接口与 RON 示例

本文对应 [换装规格 §1](sprite-skinning-2d-part-swap.md#1-资产引用与场景绑定)。资产身份取自相邻 `.meta` 的 GUID。路径字段可省略，用于定位提示。下例中 `11…11` 是骨架 GUID，`22…22` 是 Sprite GUID，`33…33` 是部件库 GUID。

## 共享骨架

`Arm.spriteskeleton.ron` 使用 `me_asset::SpriteSkeleton2DAsset`，侧车 importer 为 `SpriteSkeleton2D`。

```ron
(
    version: 1,
    skeleton: (
        next_joint_id: 2,
        joints: [
            (id: 1, name: "Root", parent_id: None,
                bind_pose: (translation: (0.0, 0.0), rotation_deg: 0.0, scale: (1.0, 1.0))),
        ],
    ),
)
```

## 部件库

`Sleeves.spriteparts.ron` 使用 `me_asset::SpriteParts2DAsset`，侧车 importer 为 `SpriteParts2D`。库的 `next_category_id` 和每个类别的 `next_part_id` 随资产保存。编辑器删除条目或恢复撤销快照时须保留相应分配上限。复制部件时保留部件自身的 `skeleton_guid`。`bind_origin` 以世界单位计，缺省为 `(0.0, 0.0)`。Sprite 切片 ID 0 表示整张图。

```ron
(
    version: 1,
    skeleton_guid: ((17, 17, 17, 17, 17, 17, 17, 17, 17, 17, 17, 17, 17, 17, 17, 17)),
    skeleton_path: "assets/Arm.spriteskeleton.ron",
    next_category_id: 21,
    categories: [
        (id: 20, name: "Sleeve", next_part_id: 202, parts: [
            (
                id: 201, name: "Cyan",
                skeleton_guid: ((17, 17, 17, 17, 17, 17, 17, 17, 17, 17, 17, 17, 17, 17, 17, 17)),
                bind_origin: (1.0, 0.0),
                mesh: (
                    source_sprite_guid: ((34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34)),
                    source_sprite_path: "assets/Cyan.png",
                    source_sprite_slice_id: 0,
                    reference_size_px: (8, 4),
                    vertices: [
                        (pos_px: (0.0, 0.0), influences: [(joint_id: 1, weight: 1.0), (joint_id: 0, weight: 0.0), (joint_id: 0, weight: 0.0), (joint_id: 0, weight: 0.0)]),
                        (pos_px: (0.0, 4.0), influences: [(joint_id: 1, weight: 1.0), (joint_id: 0, weight: 0.0), (joint_id: 0, weight: 0.0), (joint_id: 0, weight: 0.0)]),
                        (pos_px: (8.0, 4.0), influences: [(joint_id: 1, weight: 1.0), (joint_id: 0, weight: 0.0), (joint_id: 0, weight: 0.0), (joint_id: 0, weight: 0.0)]),
                    ],
                    indices: [0, 1, 2],
                ),
            ),
        ]),
    ],
)
```

`SpritePartsAssetIndex::scan` 建立 GUID 索引。`load_library` 校验库版本和 ID 结构，`load_skeleton` 校验骨架拓扑与绑定姿态。`SpritePart2D::validate` 使用已校验的骨架检查单个部件并返回 Sprite 源，Inspector 可据此逐项显示诊断。修复草稿可通过两个资产类型的 `read_draft` 读取。

## 场景实体字段

组根实体的 `stable_id` 是 100。它的 `shared_sprite_skeleton_2d` 对应 `me_render::SharedSpriteSkeleton2D`。

```ron
shared_sprite_skeleton_2d: Some((
    library_guid: ((51, 51, 51, 51, 51, 51, 51, 51, 51, 51, 51, 51, 51, 51, 51, 51)),
    library_path: "assets/Sleeves.spriteparts.ron",
)),
```

成员是组根的后代，并持有 `Simple` SpriteRenderer。共享字段对应 `me_render::SpritePartMember2D`，同根的每个类别只绑定一个成员。

```ron
sprite_skin_2d: Some((
    enabled: true,
    shared_member: Some((group_root_id: 100, category_id: 20, part_id: 201)),
)),
```

当前场景 `schema_version` 为 53，二进制魔数为 `MSCENE53`，同时保存 3D 粒子与共享骨架绑定。旧 RON 缺省两项共享字段。主线 3D 粒子的 `MSCENE52`、等距网格的 `MSCENE51`、区域定向力的 `MSCENE50` 及更早版本通过冻结解码迁移。原换装试制分支生成的同号归档从项目源或 RON 重新 Cook。
