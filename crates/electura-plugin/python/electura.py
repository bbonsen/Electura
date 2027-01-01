"""Work on an Electura project from Python, without the app.

    import electura

    with electura.open("my-board.electura") as project:
        for line in project.call("bom"):
            print(line["qty"], line["value"])
        project.edit({"op": "set", "ref": "R1", "value": "10k"})
        project.save()

The commands are the same ones the app and plugins use. Print them all with

    python3 electura.py

This file needs nothing but Python 3.8 or later and the program `electura`, which comes with the tools
of every release, or from `cargo build --release -p electura-cli`. Put the program beside this file or
on the PATH, or say where it is in the environment variable ELECTURA.
"""

import copy
import json
import os
import shutil
import subprocess
import tempfile

__all__ = ["open", "call", "commands", "Project", "Core", "Error"]

_open_file = open


class Error(Exception):
    """What Electura says about a request it cannot carry out."""


def _find_program():
    name = "electura.exe" if os.name == "nt" else "electura"
    given = os.environ.get("ELECTURA")
    if given:
        return given
    beside = os.path.join(os.path.dirname(os.path.abspath(__file__)), name)
    found = beside if os.path.isfile(beside) else shutil.which(name)
    if not found:
        raise Error("The program 'electura' was not found. Put it beside electura.py or on the PATH, or set ELECTURA to where it is.")
    return found


class Core:
    """The core of Electura, running as a program of its own that takes one command after the other."""

    def __init__(self, program=None):
        program = program or _find_program()
        try:
            self._process = subprocess.Popen([program, "serve"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding="utf-8")
        except OSError as err:
            raise Error("The program '{}' cannot be started: {}".format(program, err)) from err

    def call(self, cmd, **args):
        """Run a command and return what it gives. Raises Error with its message when it cannot."""
        try:
            self._process.stdin.write(json.dumps({"cmd": cmd, "args": args}) + "\n")
            self._process.stdin.flush()
            line = self._process.stdout.readline()
        except (OSError, ValueError) as err:
            raise Error("Electura is not running any more: {}".format(err)) from err
        if not line:
            raise Error("Electura stopped while it was working on '{}'.".format(cmd))
        reply = json.loads(line)
        if "error" in reply:
            raise Error(reply["error"])
        return reply["ok"]

    def close(self):
        try:
            self._process.stdin.close()
        except OSError:
            pass
        self._process.stdout.close()
        self._process.wait()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()


class Project:
    """A project file. `data` is the whole design, as it stands in the file."""

    def __init__(self, path, core):
        self.path = path
        self.core = core
        with _open_file(path, encoding="utf-8") as file:
            self.data = json.load(file)

    def call(self, cmd, **args):
        """Run a command on this project. The project itself is not changed by it."""
        return self.core.call(cmd, project=self.data, **args)

    def edit(self, *edits):
        """Change the design by naming parts, pins and nets, as the assistant does (`design.edit`).
        All of the edits are made, or none. Returns what was done, in words."""
        done = self.call("design.edit", edits=list(edits))
        self.data = done["project"]
        return done["did"]

    def accept(self, proposal, config=None):
        """Take over a proposal, such as `place.run` or `autoroute.run` give. Returns what was left out."""
        done = self.call("proposal.apply", proposal=proposal, config=config)
        self.data = done["project"]
        return done["skipped"]

    def copy(self):
        """The design as it is now, to compare with later or to go back to: `project.data = before`."""
        return copy.deepcopy(self.data)

    def save(self, path=None):
        """Write it to the file it came from, or to another one. The old file stays whole until the new one is."""
        path = os.path.abspath(path or self.path)
        handle, new = tempfile.mkstemp(dir=os.path.dirname(path), prefix=".electura-")
        try:
            with os.fdopen(handle, "w", encoding="utf-8", newline="\n") as file:
                json.dump(self.data, file, indent=2, ensure_ascii=False)
                file.write("\n")
            # A new file of this kind is for its owner only; the project keeps the rights it had.
            if os.path.exists(path):
                shutil.copymode(path, new)
            else:
                mask = os.umask(0)
                os.umask(mask)
                os.chmod(new, 0o666 & ~mask)
            os.replace(new, path)
        except BaseException:
            os.unlink(new)
            raise

    def close(self):
        self.core.close()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()


def open(path, program=None):
    """Open a project file."""
    core = Core(program)
    try:
        return Project(path, core)
    except BaseException:
        core.close()
        raise


def call(cmd, **args):
    """Run one command that needs no project."""
    with Core() as core:
        return core.call(cmd, **args)


def commands():
    """Everything there is: [{"name": …, "about": …}]."""
    return call("commands")


if __name__ == "__main__":
    for command in commands():
        print("{:26} {}".format(command["name"], command["about"]))
