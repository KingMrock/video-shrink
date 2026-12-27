"""Regression checks for the Windows ByteCapBench FFmpeg graph. No media required."""
import sys
import unittest
from pathlib import Path

if sys.platform == 'win32':
    from run_bytecapbench_fair import score_cmd


@unittest.skipUnless(sys.platform == 'win32', 'The fair runner uses Windows Job Objects')
class ScoringTests(unittest.TestCase):
    def graph(self, *, legacy=False, **fields):
        clip = dict(width=1920, height=1080, path='source.webm', duration=30, **fields)
        command, _ = score_cmd(clip, Path('.'), legacy=legacy)
        return command[command.index('-filter_complex') + 1]

    def test_missing_matrix_labels_both_inputs_before_scaling(self):
        tag = 'setparams=range=tv:colorspace=bt709:color_primaries=bt709:color_trc=bt709,'
        for fields in [{}, {'color_space': 'unknown'}, {'color_space': 'unspecified'}]:
            with self.subTest(fields=fields):
                graph = self.graph(**fields)
                self.assertEqual(graph.count(tag), 2)
                for stream in ('[0:v]', '[1:v]'):
                    self.assertIn(stream + tag + 'setpts=', graph)

    def test_known_matrices_and_archived_commands_remain_unchanged(self):
        archived = self.graph(legacy=True)
        self.assertNotIn('setparams=', archived)
        for matrix in ('bt709', 'bt2020nc', 'smpte170m'):
            self.assertEqual(self.graph(color_space=matrix), archived)


if __name__ == '__main__':
    unittest.main()
