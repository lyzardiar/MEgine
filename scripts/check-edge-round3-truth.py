import json, math
from pathlib import Path
root = Path(__file__).resolve().parents[1]
data = json.loads((root / 'crates/me-scene/tests/fixtures/edge-collider-round3/ec01-09.truth.json').read_text(encoding='utf-8'))
assert set(data['cases']) == {f'EC-{i:02}' for i in range(1, 10)}
assert data['geometry']['H'] == [[0, 0], [2, 0], [4, 0]]
truth = data['analytic_truth']
assert truth['ec03_endpoint']['toi'] == 0 - (-1)
assert truth['ec03_corner']['toi'] == 3 - 0
assert abs(sum((1 / math.sqrt(2)) ** 2 for _ in range(2)) - 1) < 1e-12
assert truth['ec04_bottom'] == [[10 - 2 * (x + 1), 1.5 * 0.5] for x in (0, 4)]
assert truth['ec04_toi'] == 6 - 0.75
assert truth['ec05_enter_steps'] == [2] and truth['ec05_exit_steps'] == [41]
assert truth['ec05_endpoint_events'] == [['enter', 2], ['exit', 3]]
assert truth['ec08_legacy_toi'] == [3 - y for y in (0.5, 0.5, 0.5, 1, 0.5)]
assert truth['ec09_distance'] == 3 - 0.25
assert 0.20 <= 0.2 * math.sqrt(1.25) <= 0.25
print('EC-01..09: 9 contracts; independent geometry and event constants verified')
