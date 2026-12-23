#!/usr/bin/env python3
"""Tests of how rust.yml's `create release` job gets the download guide
(docs/download-guide.md) into a release's notes. That job runs only on a
tag, so a mistake in it would first show in a published release. The tests
run the job's own scripts in bash, with a stub in place of `gh` that keeps
the release in a file, so they change nothing on GitHub:

    python tools/test_release_notes.py
"""

import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest

sys.dont_write_bytecode = True
ROOT = pathlib.Path(__file__).resolve().parent.parent
GUIDE = (ROOT / "docs/download-guide.md").read_text(encoding="utf-8")
NOTES = """## What's Changed

* A `fix` of "it" in $HOME by @someone

**Full Changelog**: v1...v2"""
GENERATED = "## What's Changed\n* generated"

# The release is $STATE/body, and there is none without that file.
GH = r"""#!/usr/bin/env bash
echo "$1 ${2##*/}" >> "$STATE/calls"
notes=
for ((i = 1; i < $#; i++)); do
  if [[ ${!i} == --notes-file ]]; then next=$((i + 1)); notes=${!next}; fi
done
case "$1 $2" in
  "release view")
    if [[ " $* " == *" --json "* && -n ${FAIL_READ:-} ]]; then exit 1; fi
    [[ -f $STATE/body ]] || exit 1
    cat "$STATE/body"
    echo
    ;;
  "api repos/owner/repo/releases/generate-notes")
    [[ " $* " == *" -f tag_name=v2 "* && -z ${FAIL_GENERATE:-} ]] || exit 1
    cat "$STATE/generated"
    echo
    ;;
  "release upload") [[ -z ${FAIL_UPLOAD:-} ]] ;;
  "release create" | "release edit") cat "$notes" > "$STATE/body" ;;
  *) exit 9 ;;
esac
"""


def git_tools():
    """The folder of Git's bash, sed and grep on Windows, else None. There
    `bash` on PATH can be WSL's, as it is from PowerShell, which doesn't
    get the variables the scripts and the stub read."""
    git = shutil.which("git") if os.name == "nt" else None
    for folder in pathlib.Path(git).parents if git else ():
        if (folder / "usr/bin/bash.exe").exists():
            return str(folder / "usr/bin")
    return None


GIT_TOOLS = git_tools()
BASH = shutil.which("bash", path=GIT_TOOLS) or "bash"


def job_scripts():
    """The `run: |` scripts of the job, in order."""
    lines = (ROOT / ".github/workflows/rust.yml").read_text(encoding="utf-8").splitlines()
    start = lines.index("    name: create release")
    scripts, script = [], None
    for line in lines[start + 1:]:
        if line.strip() and not line.startswith("    "):
            break
        if line == "        run: |":
            script = []
            scripts.append(script)
        elif script is not None:
            if line.strip() and not line.startswith(" " * 10):
                script = None
            else:
                script.append(line)
    return [textwrap.dedent("\n".join(script)) + "\n" for script in scripts]


class ReleaseNotes(unittest.TestCase):
    def run_job(self, body, **env):
        """Runs the scripts on a release with the notes `body`, or on none.
        Returns whether they all passed, the calls of `gh` and the notes."""
        with tempfile.TemporaryDirectory() as folder:
            work = pathlib.Path(folder)
            for name in ("bin", "docs", "dist", "state"):
                (work / name).mkdir()
            files = {"bin/gh": GH, "docs/download-guide.md": GUIDE, "dist/package.zip": "",
                     "state/generated": GENERATED, "state/calls": ""}
            if body is not None:
                files["state/body"] = body
            for name, text in files.items():
                (work / name).write_bytes(text.encode())
            (work / "bin/gh").chmod(0o755)
            env = {**os.environ, "STATE": "state", "GITHUB_REF_NAME": "v2",
                   "GITHUB_REPOSITORY": "owner/repo", "GH_TOKEN": "stub", **env}
            env["PATH"] = os.pathsep.join(
                filter(None, [str(work / "bin"), GIT_TOOLS, env["PATH"]]))
            # The real `gh` would change the repository's releases.
            stub = subprocess.run(
                [BASH, "--noprofile", "--norc", "-c", "[[ $(command -v gh) -ef bin/gh ]]"],
                cwd=work, env=env, capture_output=True, check=False)
            self.assertEqual(stub.returncode, 0, f"{BASH} doesn't find the stub of gh")
            passed = True
            for script in job_scripts():
                (work / "step.sh").write_bytes(script.encode())
                # As GitHub runs a step whose shell is bash.
                step = subprocess.run(
                    [BASH, "--noprofile", "--norc", "-eo", "pipefail", "step.sh"],
                    cwd=work, env=env, capture_output=True, check=False)
                if step.returncode:
                    passed = False
                    break
            calls = [call.split()[1] for call in (work / "state/calls").read_text().splitlines()]
            notes = work / "state/body"
            return passed, calls, notes.read_bytes().decode() if notes.exists() else None

    def test_no_release_gets_generated_notes_and_the_guide(self):
        self.assertEqual(self.run_job(None),
                         (True, ["view", "generate-notes", "create", "upload", "view"],
                          GENERATED + "\n\n" + GUIDE))

    def test_a_new_release_has_the_guide_whatever_fails_after_it(self):
        for failure in ("FAIL_UPLOAD", "FAIL_READ"):
            passed, _, notes = self.run_job(None, **{failure: "1"})
            self.assertEqual((passed, notes), (False, GENERATED + "\n\n" + GUIDE), failure)

    def test_no_release_is_made_without_the_generated_notes(self):
        self.assertEqual(self.run_job(None, FAIL_GENERATE="1"),
                         (False, ["view", "generate-notes"], None))

    def test_notes_with_the_guide_stay_as_they_are(self):
        notes = NOTES + "\n\n" + GUIDE
        # A maintainer's edit on the web, which saves CRLF line endings.
        edited = notes.replace("for PCs", "for a PC").replace("\n", "\r\n")
        self.assertNotIn(GUIDE, edited)
        # Wherever the maintainer put it.
        on_top = GUIDE + "\n" + NOTES
        for body in (notes, edited, on_top):
            self.assertEqual(self.run_job(body), (True, ["view", "upload", "view"], body))

    def test_notes_without_the_guide_get_it_below_their_text(self):
        # Naming the guide in a bullet isn't having it.
        for body in (NOTES, NOTES + "\n* The notes say which file to download"):
            self.assertEqual(self.run_job(body), (True, ["view", "upload", "view", "edit"],
                                                  body + "\n\n" + GUIDE))

    def test_notes_that_cannot_be_read_are_not_replaced(self):
        self.assertEqual(self.run_job(NOTES, FAIL_READ="1"),
                         (False, ["view", "upload", "view"], NOTES))

    def test_a_failed_upload_leaves_the_notes(self):
        self.assertEqual(self.run_job(NOTES, FAIL_UPLOAD="1"), (False, ["view", "upload"], NOTES))

    def test_the_guide_has_one_line_per_paragraph(self):
        """GitHub shows each line break of a release's notes."""
        lines = GUIDE.splitlines()
        self.assertRegex(lines[0], r"^#+ \w")
        self.assertEqual(lines[1], "")
        for line in lines[2:]:
            self.assertRegex(line, r"^- \*\*")


if __name__ == "__main__":
    unittest.main()
