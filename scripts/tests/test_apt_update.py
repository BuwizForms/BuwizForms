"""scripts/ci/apt_update.sh: which apt source lists it sets aside, and how often it is safe to run."""

from __future__ import annotations

import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts/ci/apt_update.sh"


# The script is bash for Ubuntu runners; on Windows there is no apt and the runner's bash does not take these paths.
NOT_WINDOWS = unittest.skipIf(sys.platform == "win32", "apt_update.sh is for the Linux runners")


@NOT_WINDOWS
class AptSourceFilterTests(unittest.TestCase):
    def run_filter(self, directory: Path, dry_run: str = "1", env_extra: dict[str, str] | None = None) -> subprocess.CompletedProcess[str]:
        command = 'source "$1"\nset_aside_third_party_source_lists "$2" "$3"\n'
        env = dict(os.environ)
        if env_extra:
            env.update(env_extra)
        return subprocess.run(
            ["bash", "-c", command, "_", str(SCRIPT), str(directory), dry_run],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )

    def test_ubuntu_sources_are_kept_and_third_party_lists_are_set_aside(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "ubuntu.sources").write_text(
                "Types: deb deb-src\n"
                "URIs: mirror+file:/etc/apt/apt-mirrors.txt\n"
                "Suites: noble noble-updates noble-backports noble-security\n"
                "Components: main restricted universe multiverse\n"
                "Signed-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg\n",
                encoding="utf-8",
            )
            (root / "microsoft.list").write_text(
                "deb [arch=amd64 signed-by=/usr/share/keyrings/microsoft.gpg] "
                "https://packages.microsoft.com/ubuntu/24.04/prod noble main\n",
                encoding="utf-8",
            )
            (root / "third-party.sources").write_text(
                "Types: deb\n"
                "URIs: https://download.example.invalid/ubuntu\n"
                "  https://backup.example.invalid/ubuntu\n"
                "Suites: stable\n"
                "Components: main\n",
                encoding="utf-8",
            )

            result = self.run_filter(root, "1")

            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("microsoft.list", result.stdout)
            self.assertIn("third-party.sources", result.stdout)
            self.assertNotIn("ubuntu.sources", result.stdout)
            self.assertTrue((root / "ubuntu.sources").exists())
            self.assertTrue((root / "microsoft.list").exists(), "a dry run moves nothing")
            self.assertTrue((root / "third-party.sources").exists(), "a dry run moves nothing")

    def test_empty_directory_is_quietly_accepted(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            result = self.run_filter(Path(tmp), "1")
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout, "")

    def test_ubuntu_hosts_and_the_runner_mirror_list_are_kept(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            mirrors = root / "apt-mirrors.txt"
            mirrors.write_text(
                "http://azure.archive.ubuntu.com/ubuntu/\tpriority:1\n"
                "https://runner-mirror.example.invalid/ubuntu/\tpriority:2\n",
                encoding="utf-8",
            )
            (root / "ubuntu-mirrors.list").write_text(
                "deb http://azure.archive.ubuntu.com/ubuntu noble main\n"
                "deb https://runner-mirror.example.invalid/ubuntu noble main\n"
                "deb http://ports.ubuntu.com/ubuntu-ports noble main\n"
                "deb https://security.ubuntu.com/ubuntu noble-security main\n",
                encoding="utf-8",
            )
            result = self.run_filter(root, "1", {"APT_MIRRORS_FILE": str(mirrors)})
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout, "")

    BLACKSMITH = ("http://archive.ubuntu.com/ubuntu/\tpriority:1\n"
                  "http://gb.archive.ubuntu.com/ubuntu/\tpriority:2\n"
                  "http://mirrors.ocf.berkeley.edu/ubuntu/\tpriority:3\n"
                  "http://azure.archive.ubuntu.com/ubuntu/\tpriority:4\n")

    def mirror_file_runs(self, mirrors: str | None, scheme: str = "mirror+file:", runs: int = 1, dry_run: str = "0"):
        """The filter over one list, as Blacksmith's image has it, whose two entries name a mirror file with this text.
        Gives the output of each run, whether the list is still there, the file's text now, and what was set aside."""
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "sources"
            aside = Path(tmp) / "set-aside"
            root.mkdir()
            path = Path(tmp) / "blacksmith-ubuntu-mirrors.txt"
            if mirrors is not None:
                path.write_text(mirrors, encoding="utf-8")
            (root / "ubuntu.sources").write_text(
                f"Types: deb\nURIs: {scheme}{path}\nSuites: noble noble-updates\nComponents: main universe\n\n"
                f"Types: deb\nURIs: {scheme}{path}\nSuites: noble-security\nComponents: main universe\n",
                encoding="utf-8",
            )
            outputs = []
            for _ in range(runs):
                result = self.run_filter(root, dry_run, {"APT_SOURCE_SET_ASIDE_DIR": str(aside)})
                self.assertEqual(result.returncode, 0, result.stderr)
                outputs.append(result.stdout)
            kept = {item.name: item.read_text(encoding="utf-8") for item in aside.iterdir()} if aside.exists() else {}
            return (outputs, (root / "ubuntu.sources").exists(),
                    path.read_text(encoding="utf-8") if path.exists() else None, kept)

    def test_other_hosts_leave_blacksmiths_mirror_file_and_a_second_run_changes_nothing(self) -> None:
        outputs, listed, now, aside = self.mirror_file_runs(self.BLACKSMITH, runs=2)
        self.assertTrue(listed)
        self.assertEqual(now, "http://archive.ubuntu.com/ubuntu/\tpriority:1\n"
                              "http://gb.archive.ubuntu.com/ubuntu/\tpriority:2\n"
                              "http://azure.archive.ubuntu.com/ubuntu/\tpriority:4\n")
        self.assertEqual(aside, {"blacksmith-ubuntu-mirrors.txt": self.BLACKSMITH})
        self.assertEqual(outputs[0].count("dropped from apt mirror list"), 1)
        self.assertIn("http://mirrors.ocf.berkeley.edu/ubuntu/", outputs[0])
        self.assertEqual(outputs[1], "")

    def test_a_dry_run_names_what_it_would_drop_and_writes_nothing(self) -> None:
        outputs, listed, now, aside = self.mirror_file_runs(self.BLACKSMITH, dry_run="1")
        self.assertIn("would drop from apt mirror list", outputs[0])
        self.assertEqual((listed, now, aside), (True, self.BLACKSMITH, {}))

    def test_a_mirror_file_with_ubuntu_hosts_only_is_left_alone(self) -> None:
        for mirrors in (
            "http://azure.archive.ubuntu.com/ubuntu/\tpriority:1\nhttp://archive.ubuntu.com/ubuntu/\tpriority:2\n",
            "# the mirrors\n\nhttps://us.archive.ubuntu.com/ubuntu/\nhttp://security.ubuntu.com/ubuntu/",
        ):
            for scheme in ("mirror+file:", "mirror+file://"):
                with self.subTest(mirrors=mirrors, scheme=scheme):
                    self.assertEqual(self.mirror_file_runs(mirrors, scheme), ([""], True, mirrors, {}))

    def test_look_alike_hosts_and_other_schemes_are_dropped(self) -> None:
        ubuntu = "http://archive.ubuntu.com/ubuntu/\n"
        for other in ("https://mirror.example.invalid/ubuntu/", "https://archive.ubuntu.com.example.invalid/ubuntu/",
                      "https://archive.ubuntu.com@example.invalid/ubuntu/", "https://notarchive.ubuntu.com/ubuntu/",
                      "file:/srv/ubuntu/", "archive.ubuntu.com"):
            for mirrors in (ubuntu + other + "\n", other + "\n" + ubuntu, ubuntu + other):
                with self.subTest(mirrors=mirrors):
                    outputs, listed, now, aside = self.mirror_file_runs(mirrors)
                    self.assertTrue(listed)
                    self.assertEqual(now, ubuntu)
                    self.assertIn(other, outputs[0])
                    self.assertEqual(list(aside.values()), [mirrors])

    def test_a_mirror_file_without_an_ubuntu_host_is_third_party(self) -> None:
        for mirrors in (None, "", "# nothing here\n", "http://mirrors.ocf.berkeley.edu/ubuntu/\tpriority:1\n"):
            with self.subTest(mirrors=mirrors):
                outputs, listed, now, aside = self.mirror_file_runs(mirrors)
                self.assertIn("set aside third-party apt source list", outputs[0])
                self.assertFalse(listed)
                self.assertEqual(now, mirrors)
                self.assertEqual(list(aside), ["ubuntu.sources"])

    def test_actual_run_is_safe_twice_and_never_overwrites_what_it_set_aside(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "sources"
            backup = Path(tmp) / "set-aside"
            root.mkdir()
            source = "deb https://packages.microsoft.com/ubuntu/24.04/prod noble main\n"
            microsoft = root / "microsoft.list"
            microsoft.write_text(source, encoding="utf-8")
            env = {"APT_SOURCE_SET_ASIDE_DIR": str(backup)}

            first = self.run_filter(root, "0", env)
            self.assertEqual(first.returncode, 0, first.stderr)
            self.assertFalse(microsoft.exists())
            self.assertEqual((backup / "microsoft.list").read_text(encoding="utf-8"), source)

            microsoft.write_text(source, encoding="utf-8")
            second = self.run_filter(root, "0", env)
            self.assertEqual(second.returncode, 0, second.stderr)
            self.assertFalse(microsoft.exists())
            self.assertEqual((backup / "microsoft.list.1").read_text(encoding="utf-8"), source)

            third = self.run_filter(root, "0", env)
            self.assertEqual(third.returncode, 0, third.stderr)


@NOT_WINDOWS
class AptUpdateRetryDecisionTests(unittest.TestCase):
    def run_decision(self, status: int, output: str) -> subprocess.CompletedProcess[str]:
        command = 'source "$1"\napt_update_needs_retry "$2" "$3"\n'
        return subprocess.run(
            ["bash", "-c", command, "_", str(SCRIPT), str(status), output],
            capture_output=True,
            text=True,
            check=False,
        )

    def test_a_nonzero_exit_retries(self) -> None:
        result = self.run_decision(100, "")
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_a_clean_zero_exit_does_not_retry(self) -> None:
        output = "Hit:1 http://archive.ubuntu.com/ubuntu noble InRelease\nReading package lists...\n"
        result = self.run_decision(0, output)
        self.assertEqual(result.returncode, 1, result.stderr)

    def test_a_zero_exit_with_a_failed_fetch_retries(self) -> None:
        for level in ("E", "W"):
            with self.subTest(level=level):
                output = (
                    "Hit:1 http://archive.ubuntu.com/ubuntu noble InRelease\n"
                    f"{level}: Failed to fetch http://security.ubuntu.com/ubuntu/dists/noble-security/InRelease 403\n"
                    "Reading package lists...\n"
                )
                result = self.run_decision(0, output)
                self.assertEqual(result.returncode, 0, result.stderr)

    def test_a_failed_fetch_must_start_the_line(self) -> None:
        output = "Reading package lists...\nSome index files failed to download; W: Failed to fetch is later in the line\n"
        result = self.run_decision(0, output)
        self.assertEqual(result.returncode, 1, result.stderr)

    def test_a_zero_exit_failed_fetch_is_retried_then_accepted_with_a_warning(self) -> None:
        command = """
source "$1"
apt-get() {
  printf '%s\\n' 'W: Failed to fetch http://archive.ubuntu.com/ubuntu/dists/noble/InRelease 403'
  return 0
}
sleep() { :; }
if apt_update_with_retries; then
  status=0
else
  status=$?
fi
printf 'status=%s\\n' "$status"
"""
        result = subprocess.run(
            ["bash", "-c", command, "_", str(SCRIPT)],
            capture_output=True,
            text=True,
            check=False,
        )
        # The bare call passed a partial update; after three tries so does this one, with a warning: the install
        # that follows fails loudly by itself if the missing index mattered.
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("status=0", result.stdout)
        self.assertEqual(result.stdout.count("W: Failed to fetch"), 3)
        self.assertIn("::warning::", result.stdout + result.stderr)

    def test_a_nonzero_exit_still_fails_after_three_tries(self) -> None:
        command = """
source "$1"
apt-get() {
  printf '%s\\n' 'E: The repository is no longer signed.'
  return 100
}
sleep() { :; }
if apt_update_with_retries; then
  status=0
else
  status=$?
fi
printf 'status=%s\\n' "$status"
"""
        result = subprocess.run(
            ["bash", "-c", command, "_", str(SCRIPT)],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("status=1", result.stdout)
        self.assertEqual(result.stdout.count("no longer signed"), 3)


class WorkflowAptPolicyTests(unittest.TestCase):
    def test_no_workflow_runs_a_bare_apt_get_update(self) -> None:
        offenders: list[str] = []
        for workflow in sorted((ROOT / ".github/workflows").glob("*.yml")):
            for number, line in enumerate(workflow.read_text(encoding="utf-8").splitlines(), 1):
                if re.fullmatch(r"\s*(?:sudo\s+)?apt-get\s+update\s*", line):
                    offenders.append(f"{workflow.relative_to(ROOT)}:{number}")
        self.assertEqual(offenders, [])


if __name__ == "__main__":
    unittest.main()
