"""Keep the scripts from opening console windows when their host gives them no console."""
import ctypes
import os
import subprocess
import sys


def restart_hidden_console():
    """Restart the running script once it has a console that has no window, if it has none.

    A console process started by a process without a console gets a console — and a window —
    of its own. From a GUI launcher or an agent host that gives its commands no console, every
    process a script starts would open one. Restarted with CREATE_NO_WINDOW the script has a
    console without a window, and everything it starts inherits that one. When the script
    already has a console (a terminal, most IDEs) this does nothing. Call it before the first
    process is started.
    """
    if os.name != 'nt' or ctypes.windll.kernel32.GetConsoleOutputCP():
        return
    # The marker stops a second restart, should the new console not be visible to the check above.
    if os.environ.get('RCC_RESTARTED'):
        return
    # The standard streams are passed on explicitly: a process given a new console takes the
    # console's streams instead, and the script's output would be lost.
    sys.exit(subprocess.call([sys.executable, *sys.argv], stdin=sys.stdin, stdout=sys.stdout,
                             stderr=sys.stderr, creationflags=subprocess.CREATE_NO_WINDOW,
                             env=dict(os.environ, RCC_RESTARTED='1')))
