"""Before and after samples for status_line.py: python3 -m unittest."""

import tempfile
import unittest
from pathlib import Path

from status_line import main, plan_fix


class Fix(unittest.TestCase):
    def fixed(self, before: str, kind: str = "spec", given: str | None = None) -> str | None:
        return plan_fix(before, kind, given)[0]

    def test_bold_forms_become_the_plain_line_keeping_the_note(self):
        self.assertEqual(
            self.fixed("# X\n\n**Status**: Draft 2026-10-17, for review.\n"),
            "# X\n\nStatus: draft 2026-10-17, for review.\n",
        )
        self.assertEqual(
            self.fixed("# X\n\n**Status:** Agreed, 2026-10-10.\n"),
            "# X\n\nStatus: accepted, 2026-10-10.\n",
        )

    def test_a_status_after_the_date_gets_its_own_line(self):
        self.assertEqual(
            self.fixed("# X\n\nDate: 2026-11-09. Issue #720. Status: accepted (#721)\n"),
            "# X\n\nDate: 2026-11-09. Issue #720.\nStatus: accepted (#721)\n",
        )

    def test_a_good_line_is_left_alone(self):
        t = "# X\n\nStatus: built in v2.2.0 (2026-12-07)\n"
        self.assertEqual(self.fixed(t), t)

    def test_unknown_words_and_missing_lines_are_left_to_a_person(self):
        self.assertIsNone(self.fixed("# X\n\n**Status**: parked until 3.0.\n"))
        self.assertIsNone(self.fixed("# X\n\nNo status here.\n"))
        self.assertIsNone(self.fixed("# X\n\n**Status**: Deferred, 2026-10-07.\n", "adr"))

    def test_a_person_names_the_word(self):
        self.assertEqual(
            self.fixed("# X\n\nBody.\n", given="withdrawn"),
            "# X\n\nStatus: withdrawn\n\nBody.\n",
        )
        self.assertEqual(
            self.fixed("# X\n\n**Status**: parked until 3.0.\n", given="withdrawn"),
            "# X\n\nStatus: withdrawn until 3.0.\n",
        )
        self.assertIsNone(self.fixed("# X\n\nBody.\n", given="parked"))

    def test_set_never_changes_a_good_status(self):
        self.assertIsNone(self.fixed("# X\n\nStatus: draft\n", given="built"))

    def test_adr_words_are_madr(self):
        self.assertEqual(
            self.fixed("# ADR: x\n\n**Status**: Accepted, 2026-10-22.\n", "adr"),
            "# ADR: x\n\nStatus: accepted, 2026-10-22.\n",
        )
        self.assertIsNone(self.fixed("# ADR: x\n\n**Status**: Built.\n", "adr"))


class Command(unittest.TestCase):
    def test_check_fails_until_fix_and_set_settle_every_record(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / "docs/plans").mkdir(parents=True)
            (root / "docs/plans/2026-01-01-a.md").write_text("# A\n\n**Status**: Draft.\n")
            (root / "docs/plans/2026-01-02-b.md").write_text("# B\n\nBody.\n")
            self.assertEqual(main(["check", d]), 1)
            self.assertEqual(main(["fix", d]), 1)
            self.assertEqual(main(["fix", d, "--set", "docs/plans/2026-01-02-b.md=built"]), 0)
            self.assertEqual(main(["check", d]), 0)
            self.assertEqual((root / "docs/plans/2026-01-02-b.md").read_text(), "# B\n\nStatus: built\n\nBody.\n")

    def test_usage(self):
        self.assertEqual(main([]), 2)
        self.assertEqual(main(["nope"]), 2)
        self.assertEqual(main(["check", "--nope"]), 2)
        self.assertEqual(main(["--help"]), 0)


if __name__ == "__main__":
    unittest.main()
