#!/usr/bin/python3
"""A stand-in org.freedesktop.ScreenSaver, for testing that animations stop.

It owns the name on whatever session bus it is started on (use a private bus),
answers GetActive and emits ActiveChanged at the requested times. It touches
nothing and starts no agent.

    dbus-run-session -- sh -c '
      /usr/bin/python3 kde/widget/tests/fake-screensaver.py --lock-after 5 &
      ...'
"""

import argparse
import sys

import gi
gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib  # noqa: E402

XML = """
<node>
  <interface name="org.freedesktop.ScreenSaver">
    <method name="GetActive">
      <arg name="active" type="b" direction="out"/>
    </method>
    <method name="Lock"/>
    <method name="SimulateUserActivity"/>
    <signal name="ActiveChanged">
      <arg name="active" type="b"/>
    </signal>
  </interface>
</node>
"""


class Saver:
    def __init__(self, lock_after, unlock_after):
        self.active = False
        self.connection = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        self.info = Gio.DBusNodeInfo.new_for_xml(XML)
        self.connection.register_object("/ScreenSaver", self.info.interfaces[0],
                                        self.on_call, None, None)
        Gio.bus_own_name_on_connection(self.connection, "org.freedesktop.ScreenSaver",
                                       Gio.BusNameOwnerFlags.NONE, None, None)
        if lock_after is not None:
            GLib.timeout_add_seconds(lock_after, self.emit, True)
        if unlock_after is not None:
            GLib.timeout_add_seconds(unlock_after, self.emit, False)

    def on_call(self, connection, sender, path, iface, method, params, invocation):
        if method == "GetActive":
            invocation.return_value(GLib.Variant("(b)", (self.active,)))
            return
        invocation.return_value(None)

    def emit(self, active):
        self.active = bool(active)
        self.connection.emit_signal(None, "/ScreenSaver", "org.freedesktop.ScreenSaver",
                                    "ActiveChanged", GLib.Variant("(b)", (self.active,)))
        print("MOCK {\"ev\":\"screensaver\",\"active\":%s}" % str(self.active).lower(),
              flush=True)
        return False


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--lock-after", type=int, default=5)
    parser.add_argument("--unlock-after", type=int, default=None)
    args = parser.parse_args()
    Saver(args.lock_after, args.unlock_after)
    GLib.MainLoop().run()
    return 0


if __name__ == "__main__":
    sys.exit(main())
