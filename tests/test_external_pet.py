"""An external companion must not disable BB monitoring or change defaults."""
import unittest
from unittest.mock import Mock, patch

from focus_anchor.ui import FocusAnchorApp


class TestExternalPet(unittest.TestCase):
    def check_mode(self, enabled):
        app = object.__new__(FocusAnchorApp)
        app._enable_pet = enabled
        app.pet = None
        app.store = Mock()
        app.store.get_bool_setting.return_value = False
        with patch('focus_anchor.ui.PetCompanionWindow') as pet, patch('focus_anchor.ui.BBMonitor') as monitor:
            FocusAnchorApp._init_pet_and_bb_monitor(app)
            self.assertEqual(pet.call_count, int(enabled))
            monitor.return_value.start.assert_called_once()
        return app

    def test_external_pet_skips_python_window(self):
        self.assertIsNone(self.check_mode(False).pet)

    def test_default_pet_still_created(self):
        self.assertIsNotNone(self.check_mode(True).pet)


class TestThreadSummary(unittest.TestCase):
    def test_bridge_summary_is_optional_and_bounded(self):
        from focus_anchor.bb_monitor import BBStateTracker
        tracker = BBStateTracker()
        snapshot = tracker.update_from_bridge({
            'recentFinished': [{'id': 'thr_1', 'title': 'Fix timer', 'lastAction': 'Saved the timer fix.'}],
            'recentThreads': [{'id': 'thr_2', 'title': 'Old thread', 'lastAction': 'x' * 400}],
        })
        self.assertEqual(snapshot.recent_finished[0].last_action, 'Saved the timer fix.')
        self.assertEqual(len(snapshot.recent_threads[0].last_action), 240)
