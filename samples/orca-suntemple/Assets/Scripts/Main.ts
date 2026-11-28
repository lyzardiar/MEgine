/// <reference path="./mengine.d.ts" />
// NVIDIA ORCA UE4 Sun Temple — Live PBR/Toon/Standard + Camera Tour
const CAM_ID = 1;
const MODE_LBL = 74;
const SWAPPABLE: Array<{ entity: number; mesh: string; materials: { pbr: string; toon: string; std: string }; cast: boolean }> = [{"entity": 24, "mesh": "Assets/Models/suntemple_m00.glb", "materials": {"pbr": "Assets/Materials/st_m00_pbr.mmat", "toon": "Assets/Materials/st_m00_toon.mmat", "std": "Assets/Materials/st_m00_std.mmat"}, "cast": true}, {"entity": 25, "mesh": "Assets/Models/suntemple_m01.glb", "materials": {"pbr": "Assets/Materials/st_m01_pbr.mmat", "toon": "Assets/Materials/st_m01_toon.mmat", "std": "Assets/Materials/st_m01_std.mmat"}, "cast": true}, {"entity": 26, "mesh": "Assets/Models/suntemple_m02.glb", "materials": {"pbr": "Assets/Materials/st_m02_pbr.mmat", "toon": "Assets/Materials/st_m02_toon.mmat", "std": "Assets/Materials/st_m02_std.mmat"}, "cast": true}, {"entity": 27, "mesh": "Assets/Models/suntemple_m03.glb", "materials": {"pbr": "Assets/Materials/st_m03_pbr.mmat", "toon": "Assets/Materials/st_m03_toon.mmat", "std": "Assets/Materials/st_m03_std.mmat"}, "cast": true}, {"entity": 28, "mesh": "Assets/Models/suntemple_m04.glb", "materials": {"pbr": "Assets/Materials/st_m04_pbr.mmat", "toon": "Assets/Materials/st_m04_toon.mmat", "std": "Assets/Materials/st_m04_std.mmat"}, "cast": true}, {"entity": 29, "mesh": "Assets/Models/suntemple_m05.glb", "materials": {"pbr": "Assets/Materials/st_m05_pbr.mmat", "toon": "Assets/Materials/st_m05_toon.mmat", "std": "Assets/Materials/st_m05_std.mmat"}, "cast": true}, {"entity": 30, "mesh": "Assets/Models/suntemple_m06.glb", "materials": {"pbr": "Assets/Materials/st_m06_pbr.mmat", "toon": "Assets/Materials/st_m06_toon.mmat", "std": "Assets/Materials/st_m06_std.mmat"}, "cast": true}, {"entity": 31, "mesh": "Assets/Models/suntemple_m07.glb", "materials": {"pbr": "Assets/Materials/st_m07_pbr.mmat", "toon": "Assets/Materials/st_m07_toon.mmat", "std": "Assets/Materials/st_m07_std.mmat"}, "cast": true}, {"entity": 32, "mesh": "Assets/Models/suntemple_m08.glb", "materials": {"pbr": "Assets/Materials/st_m08_pbr.mmat", "toon": "Assets/Materials/st_m08_toon.mmat", "std": "Assets/Materials/st_m08_std.mmat"}, "cast": true}, {"entity": 33, "mesh": "Assets/Models/suntemple_m09.glb", "materials": {"pbr": "Assets/Materials/st_m09_pbr.mmat", "toon": "Assets/Materials/st_m09_toon.mmat", "std": "Assets/Materials/st_m09_std.mmat"}, "cast": true}, {"entity": 34, "mesh": "Assets/Models/suntemple_m10.glb", "materials": {"pbr": "Assets/Materials/st_m10_pbr.mmat", "toon": "Assets/Materials/st_m10_toon.mmat", "std": "Assets/Materials/st_m10_std.mmat"}, "cast": true}, {"entity": 35, "mesh": "Assets/Models/suntemple_m11.glb", "materials": {"pbr": "Assets/Materials/st_m11_pbr.mmat", "toon": "Assets/Materials/st_m11_toon.mmat", "std": "Assets/Materials/st_m11_std.mmat"}, "cast": true}, {"entity": 36, "mesh": "Assets/Models/suntemple_m12.glb", "materials": {"pbr": "Assets/Materials/st_m12_pbr.mmat", "toon": "Assets/Materials/st_m12_toon.mmat", "std": "Assets/Materials/st_m12_std.mmat"}, "cast": true}, {"entity": 37, "mesh": "Assets/Models/suntemple_m13.glb", "materials": {"pbr": "Assets/Materials/st_m13_pbr.mmat", "toon": "Assets/Materials/st_m13_toon.mmat", "std": "Assets/Materials/st_m13_std.mmat"}, "cast": true}, {"entity": 38, "mesh": "Assets/Models/suntemple_m14.glb", "materials": {"pbr": "Assets/Materials/st_m14_pbr.mmat", "toon": "Assets/Materials/st_m14_toon.mmat", "std": "Assets/Materials/st_m14_std.mmat"}, "cast": true}, {"entity": 39, "mesh": "Assets/Models/suntemple_m15.glb", "materials": {"pbr": "Assets/Materials/st_m15_pbr.mmat", "toon": "Assets/Materials/st_m15_toon.mmat", "std": "Assets/Materials/st_m15_std.mmat"}, "cast": true}, {"entity": 40, "mesh": "Assets/Models/suntemple_m16.glb", "materials": {"pbr": "Assets/Materials/st_m16_pbr.mmat", "toon": "Assets/Materials/st_m16_toon.mmat", "std": "Assets/Materials/st_m16_std.mmat"}, "cast": true}, {"entity": 41, "mesh": "Assets/Models/suntemple_m17.glb", "materials": {"pbr": "Assets/Materials/st_m17_pbr.mmat", "toon": "Assets/Materials/st_m17_toon.mmat", "std": "Assets/Materials/st_m17_std.mmat"}, "cast": true}, {"entity": 42, "mesh": "Assets/Models/suntemple_m18.glb", "materials": {"pbr": "Assets/Materials/st_m18_pbr.mmat", "toon": "Assets/Materials/st_m18_toon.mmat", "std": "Assets/Materials/st_m18_std.mmat"}, "cast": true}, {"entity": 43, "mesh": "Assets/Models/suntemple_m19.glb", "materials": {"pbr": "Assets/Materials/st_m19_pbr.mmat", "toon": "Assets/Materials/st_m19_toon.mmat", "std": "Assets/Materials/st_m19_std.mmat"}, "cast": true}, {"entity": 44, "mesh": "Assets/Models/suntemple_m20.glb", "materials": {"pbr": "Assets/Materials/st_m20_pbr.mmat", "toon": "Assets/Materials/st_m20_toon.mmat", "std": "Assets/Materials/st_m20_std.mmat"}, "cast": true}, {"entity": 45, "mesh": "Assets/Models/suntemple_m21.glb", "materials": {"pbr": "Assets/Materials/st_m21_pbr.mmat", "toon": "Assets/Materials/st_m21_toon.mmat", "std": "Assets/Materials/st_m21_std.mmat"}, "cast": true}, {"entity": 46, "mesh": "Assets/Models/suntemple_m22.glb", "materials": {"pbr": "Assets/Materials/st_m22_pbr.mmat", "toon": "Assets/Materials/st_m22_toon.mmat", "std": "Assets/Materials/st_m22_std.mmat"}, "cast": true}, {"entity": 47, "mesh": "Assets/Models/suntemple_m23.glb", "materials": {"pbr": "Assets/Materials/st_m23_pbr.mmat", "toon": "Assets/Materials/st_m23_toon.mmat", "std": "Assets/Materials/st_m23_std.mmat"}, "cast": true}, {"entity": 48, "mesh": "Assets/Models/suntemple_m24.glb", "materials": {"pbr": "Assets/Materials/st_m24_pbr.mmat", "toon": "Assets/Materials/st_m24_toon.mmat", "std": "Assets/Materials/st_m24_std.mmat"}, "cast": true}, {"entity": 49, "mesh": "Assets/Models/suntemple_m25.glb", "materials": {"pbr": "Assets/Materials/st_m25_pbr.mmat", "toon": "Assets/Materials/st_m25_toon.mmat", "std": "Assets/Materials/st_m25_std.mmat"}, "cast": true}, {"entity": 50, "mesh": "Assets/Models/suntemple_m26.glb", "materials": {"pbr": "Assets/Materials/st_m26_pbr.mmat", "toon": "Assets/Materials/st_m26_toon.mmat", "std": "Assets/Materials/st_m26_std.mmat"}, "cast": true}, {"entity": 51, "mesh": "Assets/Models/suntemple_m27.glb", "materials": {"pbr": "Assets/Materials/st_m27_pbr.mmat", "toon": "Assets/Materials/st_m27_toon.mmat", "std": "Assets/Materials/st_m27_std.mmat"}, "cast": true}, {"entity": 52, "mesh": "Assets/Models/suntemple_m28.glb", "materials": {"pbr": "Assets/Materials/st_m28_pbr.mmat", "toon": "Assets/Materials/st_m28_toon.mmat", "std": "Assets/Materials/st_m28_std.mmat"}, "cast": true}, {"entity": 53, "mesh": "Assets/Models/suntemple_m29.glb", "materials": {"pbr": "Assets/Materials/st_m29_pbr.mmat", "toon": "Assets/Materials/st_m29_toon.mmat", "std": "Assets/Materials/st_m29_std.mmat"}, "cast": true}, {"entity": 54, "mesh": "Assets/Models/suntemple_m30.glb", "materials": {"pbr": "Assets/Materials/st_m30_pbr.mmat", "toon": "Assets/Materials/st_m30_toon.mmat", "std": "Assets/Materials/st_m30_std.mmat"}, "cast": true}, {"entity": 55, "mesh": "Assets/Models/suntemple_m31.glb", "materials": {"pbr": "Assets/Materials/st_m31_pbr.mmat", "toon": "Assets/Materials/st_m31_toon.mmat", "std": "Assets/Materials/st_m31_std.mmat"}, "cast": true}, {"entity": 56, "mesh": "Assets/Models/suntemple_m32.glb", "materials": {"pbr": "Assets/Materials/st_m32_pbr.mmat", "toon": "Assets/Materials/st_m32_toon.mmat", "std": "Assets/Materials/st_m32_std.mmat"}, "cast": true}, {"entity": 57, "mesh": "Assets/Models/suntemple_m33.glb", "materials": {"pbr": "Assets/Materials/st_m33_pbr.mmat", "toon": "Assets/Materials/st_m33_toon.mmat", "std": "Assets/Materials/st_m33_std.mmat"}, "cast": true}, {"entity": 58, "mesh": "Assets/Models/suntemple_m34.glb", "materials": {"pbr": "Assets/Materials/st_m34_pbr.mmat", "toon": "Assets/Materials/st_m34_toon.mmat", "std": "Assets/Materials/st_m34_std.mmat"}, "cast": true}, {"entity": 59, "mesh": "Assets/Models/suntemple_m35.glb", "materials": {"pbr": "Assets/Materials/st_m35_pbr.mmat", "toon": "Assets/Materials/st_m35_toon.mmat", "std": "Assets/Materials/st_m35_std.mmat"}, "cast": true}, {"entity": 60, "mesh": "Assets/Models/suntemple_m36.glb", "materials": {"pbr": "Assets/Materials/st_m36_pbr.mmat", "toon": "Assets/Materials/st_m36_toon.mmat", "std": "Assets/Materials/st_m36_std.mmat"}, "cast": true}, {"entity": 61, "mesh": "Assets/Models/suntemple_m37.glb", "materials": {"pbr": "Assets/Materials/st_m37_pbr.mmat", "toon": "Assets/Materials/st_m37_toon.mmat", "std": "Assets/Materials/st_m37_std.mmat"}, "cast": true}, {"entity": 62, "mesh": "Assets/Models/suntemple_m38.glb", "materials": {"pbr": "Assets/Materials/st_m38_pbr.mmat", "toon": "Assets/Materials/st_m38_toon.mmat", "std": "Assets/Materials/st_m38_std.mmat"}, "cast": true}, {"entity": 63, "mesh": "Assets/Models/suntemple_m39.glb", "materials": {"pbr": "Assets/Materials/st_m39_pbr.mmat", "toon": "Assets/Materials/st_m39_toon.mmat", "std": "Assets/Materials/st_m39_std.mmat"}, "cast": true}, {"entity": 64, "mesh": "Assets/Models/suntemple_m40.glb", "materials": {"pbr": "Assets/Materials/st_m40_pbr.mmat", "toon": "Assets/Materials/st_m40_toon.mmat", "std": "Assets/Materials/st_m40_std.mmat"}, "cast": true}, {"entity": 65, "mesh": "Assets/Models/suntemple_m41.glb", "materials": {"pbr": "Assets/Materials/st_m41_pbr.mmat", "toon": "Assets/Materials/st_m41_toon.mmat", "std": "Assets/Materials/st_m41_std.mmat"}, "cast": true}, {"entity": 66, "mesh": "Assets/Models/suntemple_m42.glb", "materials": {"pbr": "Assets/Materials/st_m42_pbr.mmat", "toon": "Assets/Materials/st_m42_toon.mmat", "std": "Assets/Materials/st_m42_std.mmat"}, "cast": true}, {"entity": 67, "mesh": "Assets/Models/suntemple_m43.glb", "materials": {"pbr": "Assets/Materials/st_m43_pbr.mmat", "toon": "Assets/Materials/st_m43_toon.mmat", "std": "Assets/Materials/st_m43_std.mmat"}, "cast": true}, {"entity": 68, "mesh": "Assets/Models/suntemple_m44.glb", "materials": {"pbr": "Assets/Materials/st_m44_pbr.mmat", "toon": "Assets/Materials/st_m44_toon.mmat", "std": "Assets/Materials/st_m44_std.mmat"}, "cast": true}, {"entity": 69, "mesh": "Assets/Models/suntemple_m45.glb", "materials": {"pbr": "Assets/Materials/st_m45_pbr.mmat", "toon": "Assets/Materials/st_m45_toon.mmat", "std": "Assets/Materials/st_m45_std.mmat"}, "cast": true}, {"entity": 70, "mesh": "Assets/Models/suntemple_m46.glb", "materials": {"pbr": "Assets/Materials/st_m46_pbr.mmat", "toon": "Assets/Materials/st_m46_toon.mmat", "std": "Assets/Materials/st_m46_std.mmat"}, "cast": true}, {"entity": 71, "mesh": "Assets/Models/suntemple_m47.glb", "materials": {"pbr": "Assets/Materials/st_m47_pbr.mmat", "toon": "Assets/Materials/st_m47_toon.mmat", "std": "Assets/Materials/st_m47_std.mmat"}, "cast": true}];

const PRESETS = [
  { eye: [-0.65, 1.35, -10.5], target: [-0.35, 1.75, -19.2] },
  { eye: [0.0, 5.2, 8.8], target: [0.0, 2.8, -14.0] },
  { eye: [0.0, 1.6, -24.0], target: [0.0, 1.8, -55.0] },
  { eye: [5.5, 2.2, -13.5], target: [-1.5, 1.5, -18.5] },
];

let preset = 0;
let camPos: [number, number, number] = [0.0, 5.2, 8.8];
let yaw = 0.0;
let pitch = -0.10;

function setComp(entity: number, component: string, value: unknown): void {
  engine.pushCommandJson(JSON.stringify({ op: 'setComponent', entity, component, value }));
}

function quatYXZ(y: number, p: number): [number, number, number, number] {
  const hy = y * 0.5, hp = p * 0.5;
  const sy = Math.sin(hy), cy = Math.cos(hy), sp = Math.sin(hp), cp = Math.cos(hp);
  return [cy * sp, sy * cp, -sy * sp, cy * cp];
}

function lookAtAngles(e: number[], t: number[]): [number, number] {
  const dx = t[0] - e[0], dy = t[1] - e[1], dz = t[2] - e[2];
  const len = Math.hypot(dx, dy, dz) || 1;
  return [Math.atan2(-dx / len, -dz / len), Math.atan2(dy / len, Math.hypot(dx / len, dz / len) || 1e-6)];
}

function applyMode(next: 'pbr' | 'toon' | 'std'): void {
  for (const item of SWAPPABLE) {
    setComp(item.entity, 'MeshRenderer', {
      mesh: item.mesh,
      material: item.materials[next],
      cast_shadows: item.cast,
      receive_shadows: true,
    });
  }
  const label = next === 'pbr'
    ? 'UE4 SUN TEMPLE · PBR (Multi-Scatter + CSM + Firepits)'
    : next === 'toon'
    ? 'UE4 SUN TEMPLE · TOON / CEL SHADING'
    : 'UE4 SUN TEMPLE · STANDARD (Half-Lambert + Blinn-Phong)';
  setComp(MODE_LBL, 'Text', { text: label, font: 'Assets/Fonts/NotoSansSC.ttf', font_size: 19, color: [1.0, 0.90, 0.66, 1.0], alignment: 'Left' });
}

function applyPreset(idx: number): void {
  preset = idx % PRESETS.length;
  const p = PRESETS[preset];
  camPos = [p.eye[0], p.eye[1], p.eye[2]];
  [yaw, pitch] = lookAtAngles(p.eye, p.target);
  setComp(CAM_ID, 'Transform', { position: camPos, scale: [1, 1, 1], rotation: quatYXZ(yaw, pitch) });
}

function onSceneLoaded(): void {
  [yaw, pitch] = lookAtAngles(PRESETS[0].eye, PRESETS[0].target);
}

function onTick(dt: number): void {
  const pressed = engine.input.pressedKeys || [];
  const keys = engine.input.keys || [];
  if (pressed.includes('Digit1')) applyMode('pbr');
  if (pressed.includes('Digit2')) applyMode('toon');
  if (pressed.includes('Digit3')) applyMode('std');
  if (pressed.includes('KeyC')) applyPreset(preset + 1);

  const hasMove = ['KeyW', 'KeyS', 'KeyA', 'KeyD', 'KeyQ', 'KeyE', 'ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].some((k) => keys.includes(k));
  if (hasMove) {
    const speed = (keys.includes('ShiftLeft') ? 16.0 : 6.5) * dt;
    const turn = 1.45 * dt;
    if (keys.includes('ArrowLeft')) yaw += turn;
    if (keys.includes('ArrowRight')) yaw -= turn;
    if (keys.includes('ArrowUp')) pitch = Math.min(1.2, pitch + turn * 0.8);
    if (keys.includes('ArrowDown')) pitch = Math.max(-1.2, pitch - turn * 0.8);
    const fx = -Math.sin(yaw) * Math.cos(pitch), fy = Math.sin(pitch), fz = -Math.cos(yaw) * Math.cos(pitch);
    const rx = Math.cos(yaw), rz = -Math.sin(yaw);
    if (keys.includes('KeyW')) { camPos[0] += fx * speed; camPos[1] += fy * speed; camPos[2] += fz * speed; }
    if (keys.includes('KeyS')) { camPos[0] -= fx * speed; camPos[1] -= fy * speed; camPos[2] -= fz * speed; }
    if (keys.includes('KeyD')) { camPos[0] += rx * speed; camPos[2] += rz * speed; }
    if (keys.includes('KeyA')) { camPos[0] -= rx * speed; camPos[2] -= rz * speed; }
    if (keys.includes('KeyE')) camPos[1] += speed;
    if (keys.includes('KeyQ')) camPos[1] -= speed;
    setComp(CAM_ID, 'Transform', { position: camPos, scale: [1, 1, 1], rotation: quatYXZ(yaw, pitch) });
  }
}
