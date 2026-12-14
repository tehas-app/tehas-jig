"""Samples for rename.py: python3 -m unittest."""

import contextlib
import io
import subprocess
import tempfile
import unittest
from pathlib import Path

from rename import Bad, form, load, main

MAP = """
[[name]]
old = "github_client"
new = "code_host"
kind = "identifier"
forms = ["snake", "camel"]

[[name]]
old = "github"
new = "code_host"
kind = "word"

[[name]]
old = "github_token"
new = "host_token"
kind = "setting"
forms = ["snake", "screaming"]

[[name]]
old = "gh_sync"
new = "host_sync"
kind = "verb"
forms = ["kebab"]

[[file]]
old = "src/github.rs"
new = "src/code_host.rs"

[skip]
paths = ["CHANGELOG.md"]

[carry]
path = "src/carry.rs"
"""


def run(*argv: str) -> tuple[int, str]:
    out = io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
        code = main(list(argv))
    return code, out.getvalue()


class Forms(unittest.TestCase):
    def test_each_form_from_snake(self):
        self.assertEqual(form("github_client", "camel"), "GithubClient")
        self.assertEqual(form("github_client", "kebab"), "github-client")
        self.assertEqual(form("github_client", "screaming"), "GITHUB_CLIENT")


class Tree(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = Path(self.tmp.name) / "repo"
        (self.repo / "src").mkdir(parents=True)
        self.map = Path(self.tmp.name) / "map.toml"
        self.map.write_text(MAP)
        self.write("src/github.rs", "pub struct GithubClient;\nuse github_client::x;\n")
        self.write("src/lib.rs", 'mod github; // see src/github.rs\nlet t = env("GITHUB_TOKEN");\nlet my_github_x = githubs;\n')
        self.write("docs/run.md", "Run `tehas gh-sync`, then github-client sees github_token.\n")
        self.write("CHANGELOG.md", "Added the github client.\n")
        (self.repo / "logo.png").write_bytes(b"\x89PNG\0github")

    def tearDown(self):
        self.tmp.cleanup()

    def write(self, rel, text):
        p = self.repo / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)

    def read(self, rel):
        return (self.repo / rel).read_text()

    def test_fix_rewrites_moves_and_carries_and_a_second_run_changes_nothing(self):
        code, out = run("check", str(self.map), str(self.repo))
        self.assertEqual(code, 1, out)
        self.assertTrue((self.repo / "src/github.rs").exists(), "check writes nothing")
        self.assertEqual(run("fix", str(self.map), str(self.repo))[0], 0)
        self.assertFalse((self.repo / "src/github.rs").exists())
        self.assertEqual(self.read("src/code_host.rs"), "pub struct CodeHost;\nuse code_host::x;\n")
        self.assertEqual(
            self.read("src/lib.rs"),
            'mod code_host; // see src/code_host.rs\nlet t = env("HOST_TOKEN");\nlet my_github_x = githubs;\n',
        )
        self.assertEqual(self.read("docs/run.md"), "Run `tehas host-sync`, then code_host-client sees host_token.\n")
        self.assertEqual(self.read("CHANGELOG.md"), "Added the github client.\n", "skipped paths stay")
        self.assertEqual((self.repo / "logo.png").read_bytes(), b"\x89PNG\0github", "binary files stay")
        carry = self.read("src/carry.rs")
        self.assertIn('("setting", "github_token", "host_token"),', carry)
        self.assertIn('("setting", "GITHUB_TOKEN", "HOST_TOKEN"),', carry)
        self.assertIn('("verb", "gh-sync", "host-sync"),', carry)
        self.assertNotIn('"github_client"', carry, "identifiers are carried only when asked")
        code, out = run("check", str(self.map), str(self.repo))
        self.assertEqual((code, out.splitlines()[-1]), (0, "rename.py: nothing to change"))
        self.assertIn("row src/github.rs -> src/code_host.rs: 0 in 0 files", out)

    def test_a_chain_is_refused_and_nothing_written(self):
        self.map.write_text('[[name]]\nold = "a_x"\nnew = "b_x"\nkind = "word"\n\n[[name]]\nold = "b_x"\nnew = "c_x"\nkind = "word"\n')
        self.write("f.txt", "a_x b_x\n")
        code, out = run("fix", str(self.map), str(self.repo))
        self.assertEqual(code, 2)
        self.assertIn("holds the old name 'b_x'", out)
        self.assertEqual(self.read("f.txt"), "a_x b_x\n")

    def test_a_new_name_may_extend_an_old_one_across_a_word_join(self):
        self.map.write_text('[[name]]\nold = "gh"\nnew = "gh_port"\nkind = "word"\n')
        self.write("f.txt", "gh gh_port\n")
        run("fix", str(self.map), str(self.repo))
        self.assertEqual(self.read("f.txt"), "gh_port gh_port\n")
        self.assertEqual(run("check", str(self.map), str(self.repo))[0], 0)

    def test_moves_go_through_git_when_tracked(self):
        subprocess.run(["git", "init", "-q", str(self.repo)], check=True)
        subprocess.run(["git", "-C", str(self.repo), "add", "-A"], check=True)
        subprocess.run(["git", "-C", str(self.repo), "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"], check=True)
        run("fix", str(self.map), str(self.repo))
        st = subprocess.run(["git", "-C", str(self.repo), "status", "--porcelain"], capture_output=True, text=True).stdout
        renamed = [l for l in st.splitlines() if l.startswith("R") and l.endswith("src/github.rs -> src/code_host.rs")]
        self.assertEqual(len(renamed), 1, st)


class Text(unittest.TestCase):
    def test_literal_rows_match_as_written_and_carry(self):
        with tempfile.TemporaryDirectory() as d:
            repo, m = Path(d) / "r", Path(d) / "m.toml"
            repo.mkdir()
            (repo / "a.rs").write_text("Reach::GitHub; MyReach::GitHub;\n[github]\napp_id = 1\nx[github]y\n")
            m.write_text('[[text]]\nold = "Reach::GitHub"\nnew = "Reach::CodeHost"\nkind = "identifier"\n\n'
                         '[[text]]\nold = "[github]"\nnew = "[site]"\nkind = "setting"\n\n[carry]\npath = "carry.rs"\n')
            self.assertEqual(run("fix", str(m), str(repo))[0], 0)
            self.assertEqual((repo / "a.rs").read_text(), "Reach::CodeHost; MyReach::GitHub;\n[site]\napp_id = 1\nx[site]y\n")
            self.assertIn('("setting", "[github]", "[site]"),', (repo / "carry.rs").read_text())
            self.assertEqual(run("check", str(m), str(repo))[0], 0)


class Notice(unittest.TestCase):
    def test_the_carry_module_says_the_deprecation_and_compiles(self):
        import shutil
        with tempfile.TemporaryDirectory() as d:
            repo, m = Path(d) / "r", Path(d) / "m.toml"
            repo.mkdir()
            (repo / "a.toml").write_text("[github]\n")
            m.write_text('[[text]]\nold = "[github]"\nnew = "[adapter]"\nkind = "setting"\n\n'
                         '[carry]\npath = "carry.rs"\ndeprecated = "2.2"\nremoved = "2.3"\n')
            self.assertEqual(run("fix", str(m), str(repo))[0], 0)
            text = (repo / "carry.rs").read_text()
            self.assertIn('pub const DEPRECATED_IN: &str = "2.2";', text)
            self.assertIn("pub fn notice(kind: &str, old: &str) -> Option<String>", text)
            if shutil.which("rustc") is None:
                self.skipTest("no rustc")
            main_rs = Path(d) / "main.rs"
            main_rs.write_text('mod carry;\nfn main() {\n    assert_eq!(carry::notice("setting", "[github]").unwrap(), '
                               '"setting `[github]` is deprecated since 2.2 and is not read from 2.3: use `[adapter]`");\n'
                               '    assert_eq!(carry::notice("setting", "[x]"), None);\n}\n')
            shutil.copy(repo / "carry.rs", Path(d) / "carry.rs")
            out = Path(d) / "t"
            r = subprocess.run(["rustc", "--edition", "2021", "-o", str(out), str(main_rs)], capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertEqual(subprocess.run([str(out)]).returncode, 0)

    def test_deprecated_needs_removed(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "m.toml"
            p.write_text('[carry]\npath = "c.rs"\ndeprecated = "2.2"\n')
            with self.assertRaises(Bad):
                load(p)


class Clash(unittest.TestCase):
    def test_check_flags_a_new_name_already_in_the_tree(self):
        with tempfile.TemporaryDirectory() as d:
            repo, m = Path(d) / "r", Path(d) / "m.toml"
            repo.mkdir()
            (repo / "a.sh").write_text("TEHAS_GITHUB_API=1\nTEHAS_ADAPTER_API=2\n")
            m.write_text('[[name]]\nold = "tehas_github_api"\nnew = "tehas_adapter_api"\nkind = "word"\nforms = ["screaming"]\n')
            code, out = run("check", str(m), str(repo))
            self.assertEqual(code, 1)
            self.assertIn("row TEHAS_GITHUB_API -> TEHAS_ADAPTER_API: 1 in 1 files; NEW NAME ALREADY IN THE TREE 1 times", out)


class Refused(unittest.TestCase):
    def bad(self, text):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "m.toml"
            p.write_text(text)
            with self.assertRaises(Bad) as e:
                load(p)
            return str(e.exception)

    def test_a_new_name_that_holds_an_old_one(self):
        self.assertIn("holds the old name", self.bad('[[name]]\nold = "github"\nnew = "github_port"\nkind = "word"\nforms = ["kebab"]\n'))

    def test_one_name_two_ways(self):
        self.assertIn("both rename", self.bad('[[name]]\nold = "gh"\nnew = "a"\nkind = "word"\n[[name]]\nold = "gh"\nnew = "b"\nkind = "word"\n'))

    def test_carried_names_need_a_module(self):
        self.assertIn("[carry]", self.bad('[[name]]\nold = "gh_x"\nnew = "y"\nkind = "setting"\n'))

    def test_unknown_kind_and_non_snake(self):
        self.assertIn("kind", self.bad('[[name]]\nold = "a"\nnew = "b"\nkind = "type"\n'))
        self.assertIn("snake", self.bad('[[name]]\nold = "GitHub"\nnew = "b"\nkind = "word"\n'))

    def test_wrong_usage_exits_2(self):
        self.assertEqual(run("move")[0], 2)
        self.assertEqual(run("check", "/no/such/map.toml")[0], 2)


if __name__ == "__main__":
    unittest.main()
