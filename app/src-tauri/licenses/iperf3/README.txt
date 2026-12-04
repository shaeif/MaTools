Third-party programs in this folder
===================================

MaTools' Speed Test runs iperf3, which comes in this folder with the
Cygwin library it needs. Both are separate programs from MaTools, under
their own licences.

iperf3 3.22.1 (iperf3.exe)
  Licence:  BSD-style, see iperf3-LICENSE.txt
  Source:   https://github.com/esnet/iperf (tag 3.22.1)
  Built for Windows by https://github.com/ar51an/iperf3-win-builds
  (release 3.22.1, iperf-3.22.1-win64.zip)

Cygwin 3.6.12 (cygwin1.dll)
  Licence:  GNU Lesser General Public License version 3 or later,
            see cygwin-CYGWIN_LICENSE.txt (which parts are under which
            licence), cygwin-COPYING.LIB.txt (LGPLv3) and
            cygwin-COPYING.txt (GPLv3, which the LGPL builds on)
  Source:   https://cygwin.com/cgit/newlib-cygwin/ (tag cygwin-3.6.12),
            mirrored at https://github.com/cygwin/cygwin

You may replace cygwin1.dll with another build of the same Cygwin version,
for example one built from the source above.
