Shackline for Windows (64-bit)
==============================

An independent radio-amateur client for FreeSTAR TetraX. Not affiliated with or
endorsed by FreeSTAR, TetraX or TetraPack. For licensed radio amateurs, for
non-commercial use of the network. Early software: expect faults.

To start
  1. Unzip the whole folder somewhere, then run shackline_app.exe.
     The program is not signed, so Windows may warn you: "More info", then "Run anyway".
  2. Press "Set up voice". This is needed once. It fetches ETSI's TETRA speech codec
     from etsi.org and the TinyCC compiler from savannah.gnu.org (about 1.3 MB), and
     builds the codec on your computer, in .shackline\codec in your user folder.
     The codec is ETSI's and stays under ETSI's terms. Do not pass the built file on.
     TinyCC is by Fabrice Bellard and others, under the GNU LGPL.
  3. Enter your DMR ID, the TetraX password and a talkgroup (9990 is the parrot).
     Leave ESSID empty unless you want to try it: if the login is refused, clear it.
     Test on the parrot before talking elsewhere.
     Shackline has no text messaging. If FreeSTAR texts you a personal password
     on first login, read it with another client or radio.

Updates
  Shackline looks on GitHub for a newer release when it starts, and says if there
  is one. It is only installed when you press Update, and only if it carries the
  author's signature. Settings can turn the looking off.

With several talkgroups joined, Shackline scans them. Turn Scan off, above the
list, to hear only the group marked Transmit.

The "Sound on" button beside the talk bar mutes what you receive.
Under the RX and TX sliders, the TX light shows red while you transmit and the RX
light shows while a station is heard. Each bar shows how loud the audio is.
TetraX gives no radio signal strength, so the bars measure audio level only.
A transmission stops by itself after 60 seconds; Settings offers 30 to 180, and
the talk button counts down.

Click a callsign on the main screen (the banner, a call's title or Last heard) to
open its page on QRZ.com in your browser. Click elsewhere in a Last heard row to
put the station in the call box.

The window opens where you left it, at the same size. If your screens have
changed so that it no longer fits, it opens in the usual place.

Settings > Appearance picks a colour theme. As installed it follows the computer's
light or dark setting.

Casting
  The cast button on the top bar plays what you receive on a Google TV, Chromecast
  or Nest speaker on your network, a few seconds behind. If Windows asks, allow
  Shackline on private networks. The audio crosses your network unencrypted.

Settings > Backup and restore saves your settings to a file in a folder you
choose, by hand or by itself, and puts them back. Your password is never in it.

What you hear and what you send is recorded in Shackline-recordings in your user
folder (the newest 50). Settings can change that or turn it off.

Source code and licence
  Shackline is free software under the GNU General Public License, version 3
  (LICENSE.txt). Source: https://github.com/Russell-KV4S/shackline
  Other libraries: THIRD-PARTY-LICENSES.txt.
  ETSI's codec is not part of Shackline and is not covered by its licence, and
  nor is the Buy Me a Coffee button image shown in Settings, which is theirs.
