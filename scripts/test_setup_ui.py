"""Guard the desktop integration points that require a graphical session."""
from pathlib import Path
import unittest

app = Path(__file__).resolve().parents[1] / 'crates/ui/src/app'


class SetupUI(unittest.TestCase):
    def test_no_header_tint(self):
        root = (app / 'render_root.rs').read_text()
        self.assertTrue('top_scrim_h: 0.0' in root and 'top_fade' not in root)

    def test_round_icons_for_both_scopes(self):
        spaces = (app / 'spaces.rs').read_text()
        self.assertTrue('project_icons' in spaces and 'icon-choice' in spaces and '.rounded_full()' in spaces)

    def test_returning_user_detection(self):
        self.assertIn('check_new_clis', (app / 'init.rs').read_text().split('app.restore_companions(window, cx);')[1][:160])


if __name__ == '__main__':
    unittest.main()
