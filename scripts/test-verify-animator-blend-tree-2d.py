#!/usr/bin/env python3
"""Mutation tests for BT2D fixed-step reconciliation."""
import copy
import importlib.util
import json
import tempfile
import unittest
from pathlib import Path

spec=importlib.util.spec_from_file_location('bt2d',Path(__file__).with_name('verify-animator-blend-tree-2d.py'))
m=importlib.util.module_from_spec(spec); spec.loader.exec_module(m)

IDENTITIES = Path(__file__).with_name('animator-blend-tree-2d-directional-identities.json')


def sample():
    ids = m.load(IDENTITIES)
    m.validate_identities(ids)
    rows=[]
    for i,(p,weights,dominant,x,opacity,frame,events) in enumerate(m.TRUTH):
        children=[{'role':'state','kind':'center' if j==0 else 'direction','index':None if j==0 else j-1,
                   'coordinate':m.COORDS[j],'clip_guid':ids['clips'][n], 'raw_tick':i,'local_tick':i%m.DURATIONS[j],
                   'weight':weights[j], 'dominant':n==dominant} for j,n in enumerate(m.NAMES)]
        frame_guid = ids['slices'][str(frame)]['guid']
        channels={'sprite':{'slice':frame,'frame_guid':frame_guid,'opacity':opacity},
                  'canvas':{'slice':frame,'frame_guid':frame_guid,'opacity':opacity,'x':x}}
        sent=[{'state': 'Move', 'clip_guid': ids['clips'][n[0]], 'tick': int(n[1:]), 'function': n,
               'marker_index': ids['clip_events'][n[0]].index(n), 'slot': 0, 'parameter': None} for n in events]
        rows.append({'step':i,'state':'Move','state_time':i/60,'normalized_time':(i%8)/8,
                     'clip_guid':ids['clips'][dominant],'local_tick':i%m.oracle.DURATIONS[dominant],
                     'parameter_input':p,'parameter_effective':[0 if isinstance(v,str) else v for v in p],
                     'children':children,'channels':channels,'events':sent,
                     'transition':{'edge':None,'started':False,'completed':False,'weight':None,'active':None,'interrupted':None,'frozen_source':None}})
    return {'weights':rows},ids

def add_variants(data, ids):
    for name, truth in m.oracle.variant_cases().items():
        data[name] = [m.expected_row(step, row, ids, name) for step, row in enumerate(truth)]


class Tests(unittest.TestCase):
    def setUp(self): self.data,self.ids=sample()
    def reject(self):
        with self.assertRaises(m.Difference): m.validate_main(self.data,self.ids,'editor')
    def test_valid(self):
        m.validate_main(self.data,self.ids,'editor'); m.validate_main(copy.deepcopy(self.data),self.ids,'player'); m.compare(self.data,copy.deepcopy(self.data))
    def test_missing_variants_are_rejected(self):
        with self.assertRaisesRegex(m.Difference, 'missing seam_positive'): m.validate(self.data,self.ids,'editor')
    def test_full_variants_and_mutations(self):
        add_variants(self.data,self.ids)
        m.validate(self.data,self.ids,'editor')
        self.data['transition'][8]['channels']['canvas']['x'] += .00002
        with self.assertRaises(m.Difference): m.validate(self.data,self.ids,'editor')
    def test_both_hosts_same_wrong_value_rejected(self):
        add_variants(self.data,self.ids)
        self.data['weights'][2]['channels']['canvas']['x'] += .001
        editor=copy.deepcopy(self.data); player=copy.deepcopy(self.data)
        m.compare(editor,player)
        for host in (editor,player):
            with self.assertRaises(m.Difference): m.validate(host,self.ids,'host')
    def test_near_tie_dominant_is_exact(self):
        self.assertEqual('N',m.oracle.case(1,1+1e-6)['dominant'])
        self.assertEqual('E',m.oracle.case(1,1-1e-6)['dominant'])
        add_variants(self.data,self.ids)
        row=self.data['tie_north'][0]
        row['children'][2]['dominant']=False; row['children'][1]['dominant']=True
        with self.assertRaises(m.Difference): m.validate(self.data,self.ids,'editor')
    def test_repeat_difference_rejected(self):
        add_variants(self.data,self.ids)
        repeat=copy.deepcopy(self.data); repeat['seam_positive'][0]['events'].clear()
        with self.assertRaises(m.Difference): m.compare(self.data,repeat)
    def test_invalid_axis_preserves_other_axis(self):
        add_variants(self.data,self.ids)
        self.data['x_nan'][0]['parameter_effective'][1]=0
        with self.assertRaises(m.Difference): m.validate(self.data,self.ids,'editor')
    def test_frozen_source_change_rejected(self):
        add_variants(self.data,self.ids)
        self.data['interrupt'][10]['transition']['frozen_source']['canvas']['x']+=.01
        with self.assertRaises(m.Difference): m.validate(self.data,self.ids,'editor')
    def test_transition_truth_matches_authored_boundaries(self):
        rows = m.oracle.transition_cases()
        self.assertEqual([13, 7, 11], [len(rows[name]) for name in ('transition', 'exit_truncation', 'interrupt')])
        transition = rows['transition']
        self.assertEqual(['C6', 'C0'], transition[6]['events'])
        for step, x, opacity, slice_id, events in (
            (8, 862/15, 19/30, 1, ['C2', 'D0']),
            (9, 807/15, .65, 6, ['D1']),
            (10, 80.4, .85, 6, []),
            (11, 100, 1, 6, []),
            (12, 0, .25, 2, ['E0']),
        ):
            with self.subTest(step=step):
                actual = transition[step]
                self.assertAlmostEqual(x, actual['pose'][0])
                self.assertAlmostEqual(opacity, actual['pose'][1])
                self.assertEqual((slice_id, events), (actual['pose'][2], actual['events']))
        self.assertEqual(['C6', 'D0'], rows['exit_truncation'][6]['events'])
        interrupted = rows['interrupt']
        self.assertEqual(interrupted[9]['frozen'], interrupted[10]['frozen'])
        self.assertAlmostEqual(interrupted[9]['pose'][0], 8877/225)
        self.assertAlmostEqual(interrupted[9]['pose'][1], 163/300)
        self.assertAlmostEqual(interrupted[10]['pose'][0], 5769/225)
        self.assertAlmostEqual(interrupted[10]['pose'][1], 131/300)
        self.assertEqual(2, interrupted[10]['pose'][2])

    def test_both_hosts_same_wrong_noncheckpoint_step_rejected(self):
        add_variants(self.data, self.ids)
        mutations = (
            ('transition', 7, ('channels', 'canvas', 'x'), 42, 'channels.canvas.x'),
            ('transition', 10, ('children', 1, 'raw_tick'), 9, r'children\[1\].raw_tick'),
            ('transition', 10, ('children', 1, 'weight'), .9, r'children\[1\].weight'),
            ('transition', 10, ('transition', 'active', 'target_tick'), 1, 'transition.active.target_tick'),
            ('exit_truncation', 2, ('events',), [], 'events'),
            ('exit_truncation', 5, ('channels', 'sprite', 'opacity'), .2, 'channels.sprite.opacity'),
            ('interrupt', 7, ('state_time',), 6/60, 'state_time'),
            ('interrupt', 10, ('transition', 'frozen_source', 'sprite', 'slice'), 2, 'frozen_source.sprite.slice'),
            ('interrupt', 10, ('events',), copy.deepcopy(self.data['interrupt'][9]['events']), 'events'),
        )
        for case, step, keys, bad, field in mutations:
            with self.subTest(case=case, step=step, keys=keys):
                editor = copy.deepcopy(self.data)
                target = editor[case][step]
                for key in keys[:-1]:
                    target = target[key]
                target[keys[-1]] = bad
                player = copy.deepcopy(editor)
                m.compare(editor, player)
                for label, host in [('editor', editor), ('player', player)]:
                    with self.assertRaisesRegex(m.Difference, rf'{label}\.{case}\.F{step}\..*{field}'):
                        m.validate(host, self.ids, label)

    def test_shared_event_order_error_rejected(self):
        add_variants(self.data, self.ids)
        for case, step in [('transition', 6), ('transition', 8), ('exit_truncation', 6)]:
            with self.subTest(case=case, step=step):
                editor = copy.deepcopy(self.data)
                editor[case][step]['events'].reverse()
                player = copy.deepcopy(editor)
                m.compare(editor, player)
                for label, host in [('editor', editor), ('player', player)]:
                    with self.assertRaisesRegex(m.Difference, rf'{label}\.{case}\.F{step}\.events'):
                        m.validate(host, self.ids, label)

    def test_boundary_inputs_cannot_be_rounded_to_zero(self):
        add_variants(self.data, self.ids)
        for case in ('negative_zero', 'subnormal'):
            with self.subTest(case=case):
                editor = copy.deepcopy(self.data)
                editor[case][0]['parameter_input'][0] = 0.0
                with self.assertRaisesRegex(m.Difference, 'parameter_input'):
                    m.validate(editor, self.ids, 'editor')

    def test_fixture_manifest_resolves_texture_per_slice(self):
        add_variants(self.data, self.ids)
        center = self.data['weights'][0]['channels']['sprite']
        main = self.data['weights'][2]['channels']['sprite']
        west = self.data['reverse_ray'][0]['channels']['canvas']
        self.assertEqual((1, '201f15ed-6414-5f18-9fdd-694fbb5ce0f6'), (center['slice'], center['frame_guid']))
        self.assertEqual((2, 'cd08489a-be46-5cd1-bd06-1b778c87f03b'), (main['slice'], main['frame_guid']))
        self.assertEqual((4, 'b37e799a-f5ca-5d6d-a66c-ce1d39725757'), (west['slice'], west['frame_guid']))
        self.data['weights'][0]['channels']['canvas']['frame_guid'] = main['frame_guid']
        with self.assertRaisesRegex(m.Difference, 'editor.weights.F0.channels.canvas.frame_guid'):
            m.validate(self.data, self.ids, 'editor')

    def test_missing_tracks_rejects_regular_north_identity(self):
        add_variants(self.data, self.ids)
        self.assertEqual('602270aa-bff3-5bae-8ad4-e5d3ce8fe58b', self.data['missing_tracks'][3]['clip_guid'])
        m.validate(self.data, self.ids, 'editor')
        for step, key, field in [(2, 'child', r'children\[2\].clip_guid'), (3, 'primary', 'clip_guid')]:
            with self.subTest(step=step, key=key):
                data = copy.deepcopy(self.data)
                row = data['missing_tracks'][step]
                target = row['children'][2] if key == 'child' else row
                target['clip_guid'] = self.ids['clips']['N']
                with self.assertRaisesRegex(m.Difference, rf'editor.missing_tracks.F{step}.{field}'):
                    m.validate(data, self.ids, 'editor')

    def test_event_identity_uses_variant_clip_and_animation_slot(self):
        truth = m.oracle.moving(0, [0, 1], [0, 0, 1, 0, 0], 'N', m.oracle.pose(20, .75, 3),
                                ['N0'], canvas=m.oracle.pose(20, 1, 6))
        row = m.expected_row(0, truth, self.ids, 'missing_tracks')
        event = row['events'][0]
        self.assertEqual(('602270aa-bff3-5bae-8ad4-e5d3ce8fe58b', 0, 0),
                         (event['clip_guid'], event['slot'], event['marker_index']))
        add_variants(self.data, self.ids)
        for field, value in [('slot', self.ids['event_receiver']['script_slot_id']), ('marker_index', 1)]:
            with self.subTest(field=field):
                data = copy.deepcopy(self.data)
                data['weights'][0]['events'][0][field] = value
                with self.assertRaisesRegex(m.Difference, rf'editor.weights.F0.events\[0\].{field}'):
                    m.validate(data, self.ids, 'editor')

    def test_missing_step(self): self.data['weights'].pop(2); self.reject()
    def test_duplicate_step(self): self.data['weights'][3]['step']=2; self.reject()
    def test_continuous_outside_tolerance(self): self.data['weights'][2]['channels']['canvas']['x']+=.00002; self.reject()
    def test_extra_event(self): self.data['weights'][2]['events'].append(copy.deepcopy(self.data['weights'][2]['events'][0])); self.reject()
    def test_missing_event(self): self.data['weights'][2]['events'].clear(); self.reject()
    def test_event_order(self): self.data['weights'][4]['events'].reverse(); self.reject()
    def test_wrong_identity(self): self.data['weights'][2]['children'][1]['clip_guid']='wrong'; self.reject()
    def test_nonfinite(self): self.data['weights'][1]['children'][0]['weight']=float('nan'); self.reject()


class NativeTests(unittest.TestCase):
    def setUp(self):
        self.ids = m.load(IDENTITIES)
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.path = Path(temp.name)
        self.reports = {}
        for name, truth in m.native_cases().items():
            rows = []
            sequence = 0
            diagnostic = []
            for step, expected in enumerate(truth):
                row = m.native_row(step, expected, self.ids, name, sequence)
                sequence += len(row['events'])
                row['channels'] = self.channels(row['channels'])
                transition = row['transition']
                if transition['frozen_channels'] is not None:
                    transition['frozen_channels'] = self.channels(transition['frozen_channels'])
                for axis, value in zip('XY', expected['input']):
                    if isinstance(value, str) and not diagnostic:
                        diagnostic = [{'state': 'Move', 'kind': 'InvalidRuntimeParameter',
                                       'detail': f'invalid runtime axis {axis};'}]
                row['diagnostics'] = diagnostic
                rows.append(row)
            self.reports[name] = {'schema_version': 1, 'case': name, 'steps': rows,
                                  'event_summary': {'dispatched': sequence, 'slot_commits': sequence,
                                                    'slot_rollbacks': 0, 'skipped': 0, 'warnings': 0}}

    @staticmethod
    def channels(properties):
        return [{'slot': slot, 'property': prop, 'value': value} for prop, (slot, value) in properties.items()]

    def write(self, reports):
        for name, report in reports.items():
            (self.path / f'{name}.json').write_text(json.dumps(report), encoding='utf-8')

    def test_full_native_shape(self):
        self.write(self.reports)
        self.assertEqual(58, sum(len(report['steps']) for report in m.validate_native(self.path, self.ids, 'editor').values()))

    def test_partial_native_input_cannot_pass_full_validation(self):
        self.write({name: self.reports[name] for name in m.UPSTREAM_CASES})
        self.assertEqual(5, len(m.validate_native(self.path, self.ids, 'editor', upstream_only=True)))
        with self.assertRaisesRegex(FileNotFoundError, 'no-center.json'):
            m.validate_native(self.path, self.ids, 'editor')

    def test_same_wrong_native_rows_are_rejected_by_each_host(self):
        mutations = [
            ('weights', 0, ('channels', 0, 'slot'), 2, 'SpriteFrame.slot'),
            ('weights', 4, ('events', 0, 'sequence'), 10, 'events.*sequence'),
            ('near-boundary', 0, ('children', 2, 'weight'), 0, 'weight support'),
            ('invalid-axes', 2, ('trees', 0, 'parameter_fallback', 0), True, 'parameter_fallback'),
            ('missing-tracks', 4, ('events', 0, 'clip_guid'), self.ids['clips']['N'], 'events.*clip_guid'),
            ('transition', 10, ('children', 1, 'raw_tick'), 9, 'children.*raw_tick'),
            ('interrupt', 10, ('transition', 'frozen_channels', 4, 'value', 0), 0, 'frozen_channels.*AnchoredPosition'),
        ]
        for name, step, keys, value, error in mutations:
            with self.subTest(case=name, step=step, keys=keys):
                reports = copy.deepcopy(self.reports)
                target = reports[name]['steps'][step]
                for key in keys[:-1]:
                    target = target[key]
                target[keys[-1]] = value
                self.write(reports)
                m.compare(reports, copy.deepcopy(reports))
                for host in ('editor', 'player'):
                    with self.assertRaisesRegex(m.Difference, rf'{host}.{name}.F{step}.*{error}'):
                        m.validate_native(self.path, self.ids, host)


if __name__=='__main__': unittest.main()
