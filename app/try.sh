#!/bin/bash
# try.sh PROGRAM: starts the finished app and has it work, on whichever system this is
case "$(uname)" in
  Linux) xvfb-run -a -s "-screen 0 1280x900x24" dbus-run-session -- bash -c "xfwm4 >/dev/null 2>&1 & sleep 1; python3 try.py $1 mousepad" ;;
  Darwin) python3 try.py "$1" TextEdit ;;
  *) python try.py "$1.exe" notepad ;;
esac
