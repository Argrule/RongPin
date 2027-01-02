import unittest
from datetime import datetime, timezone
from unittest.mock import Mock

from scripts.release_packages import complete, find_build, packages


REPO = "owner/app"
SHA = "a" * 40
VERSION = "1.2.3"


def run(**overrides):
    return dict({
        "id": 10, "head_sha": SHA, "head_branch": "main", "event": "push",
        "head_repository": {"full_name": REPO}, "path": ".github/workflows/windows.yml",
        "status": "completed", "conclusion": "success", "display_title": "Build",
    }, **overrides)


def artifacts():
    return [{"name": name, "size_in_bytes": 42, "expired": False,
             "expires_at": "2099-01-01T00:00:00Z", "digest": "sha256:" + "a" * 64}
            for name in packages(VERSION)]


class ReleaseSelection(unittest.TestCase):
    def choose(self, *pages):
        self.fetch = Mock(side_effect=pages)
        self.sleep = Mock()
        return find_build(REPO, SHA, 99, VERSION, self.fetch, self.sleep)

    def test_exact_main_build(self):
        self.assertEqual(self.choose([run()], artifacts()), 10)
        self.sleep.assert_not_called()
        self.assertIn("head_sha=" + SHA, self.fetch.call_args_list[0].args[0])

    def test_manual_build_but_not_another_publication(self):
        manual = run(event="workflow_dispatch", display_title="Manual desktop build")
        self.assertEqual(self.choose([manual], artifacts()), 10)

    def test_wait_for_main_even_when_tag_arrives_first(self):
        self.assertEqual(self.choose([], [run(status="queued")], [run(status="in_progress")],
                                     [run()], artifacts()), 10)
        self.assertEqual(self.sleep.call_count, 3)

    def test_no_build_or_untrusted_source(self):
        ignored = [run(id=99), run(head_sha="b"*40), run(head_branch="dev"),
                   run(event="pull_request"), run(path=".github/workflows/other.yml"),
                   run(head_repository={"full_name": "fork/app"}),
                   run(event="workflow_dispatch", display_title="Publish main", status="queued")]
        self.assertIsNone(self.choose(ignored, ignored, ignored))
        self.assertIsNone(self.choose([], [], []))

    def test_failed_or_cancelled_build(self):
        for conclusion in ("failure", "cancelled"):
            self.assertIsNone(self.choose([run(status="in_progress")], [run(conclusion=conclusion)]))

    def test_never_mix_partial_runs(self):
        self.assertIsNone(self.choose([run(), run(id=9)], artifacts()[:3], artifacts()[3:]))

    def test_incomplete_or_expired(self):
        for change in ({"expired": True}, {"size_in_bytes": 0}, {"digest": None},
                       {"expires_at": "2020-01-01T00:00:00Z"}, {"name": "wrong-version.dmg"}):
            files = artifacts()
            files[0].update(change)
            self.assertIsNone(self.choose([run()], files))

    def test_packages_include_both_macs(self):
        names = packages(VERSION)
        self.assertEqual(len(names), 5)
        for cpu in ("arm64", "x64"):
            self.assertIn(f"RongPin-{VERSION}-macos-{cpu}.dmg", names)
        self.assertFalse(complete(artifacts()[:-1], VERSION, datetime.now(timezone.utc)))

    def test_api_failure_is_not_missing_build(self):
        with self.assertRaises(TimeoutError):
            self.choose(TimeoutError())
