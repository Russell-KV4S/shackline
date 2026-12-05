/// The settings screen.
library;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'session.dart';
import 'theme.dart';

void openSettings(BuildContext context, Session session) {
  // Nothing stays on the air behind another screen.
  session.release();
  Navigator.push<void>(context, MaterialPageRoute(builder: (_) => SettingsPage(session)));
}

/// The gear on the login screen; once connected, settings are at the foot of the menu.
class SettingsButton extends StatelessWidget {
  const SettingsButton(this.session, {super.key});

  final Session session;

  @override
  Widget build(BuildContext context) => IconButton(
        icon: const Icon(Icons.settings_outlined, size: 20),
        color: Palette.page,
        tooltip: 'Settings',
        onPressed: () => openSettings(context, session),
      );
}

class SettingsPage extends StatefulWidget {
  const SettingsPage(this.session, {super.key});

  final Session session;

  @override
  State<SettingsPage> createState() => _SettingsPageState();
}

class _SettingsPageState extends State<SettingsPage> {
  late final _callsign = TextEditingController(text: widget.session.callsign);

  Session get session => widget.session;

  @override
  void initState() {
    super.initState();
    session.addListener(_watch);
  }

  @override
  void dispose() {
    session.removeListener(_watch);
    _callsign.dispose();
    super.dispose();
  }

  /// A call must not ring unseen behind this screen.
  void _watch() {
    if (session.call.phase != Phase.incoming) return;
    final route = ModalRoute.of(context);
    if (route != null && route.isCurrent) Navigator.pop(context);
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: TopBar(
        leading: IconButton(icon: const Icon(Icons.arrow_back), color: Palette.page, tooltip: 'Back', onPressed: () => Navigator.pop(context)),
      ),
      body: ListenableBuilder(
        listenable: session,
        builder: (context, _) => Align(
          alignment: Alignment.topCenter,
          child: SingleChildScrollView(
            padding: const EdgeInsets.all(24),
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 560),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: 20,
                children: [
                  const Text('Settings', style: TextStyle(fontSize: 24, fontWeight: FontWeight.w700)),
                  _section('Login', _login()),
                  _section('Talk button', _talkButton()),
                  _section('About', const [
                    Text('Shackline is an independent program that works with FreeSTAR TetraX. It is not affiliated with or endorsed by FreeSTAR, TetraX or TetraPack.'),
                    Text("Its own code is licensed GPL-3.0. Speech uses ETSI's TETRA codec, which is not part of Shackline.", style: TextStyle(color: Palette.soft, fontSize: 13)),
                  ]),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _section(String title, List<Widget> children) => Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: 8,
        children: [
          Text(title, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w700)),
          Material(
            color: Palette.page,
            shape: RoundedRectangleBorder(side: const BorderSide(color: Palette.rule), borderRadius: BorderRadius.circular(4)),
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: 12, children: children),
            ),
          ),
        ],
      );

  Widget _fact(String name, String value) => Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(width: 110, child: Text(name, style: const TextStyle(color: Palette.soft))),
          Expanded(child: Text(value, style: const TextStyle(fontWeight: FontWeight.w600))),
        ],
      );

  List<Widget> _login() {
    final known = session.id != 0;
    return [
      if (!known)
        const Text('Enter your DMR ID and password on the login screen.')
      else ...[
        _fact('DMR ID', '${session.id}'),
        _fact('Network', 'FreeSTAR TetraX, tetra.freestar.network'),
        _fact('Talkgroups', session.groups.isEmpty ? 'None' : session.groups.join(', ')),
        _fact('Password', session.remember && session.hasPassword ? 'Saved in the secure store on this computer' : 'Not saved; asked for at the next start'),
        _fact('Save calls', session.record ? 'On, in Shackline-recordings in your user folder' : 'Off'),
      ],
      TextField(
        key: const Key('settings-callsign'),
        controller: _callsign,
        style: mono.copyWith(fontSize: 16),
        decoration: boxed('Callsign', helper: 'Shown beside your ID. Not sent to the network.'),
        textCapitalization: TextCapitalization.characters,
        inputFormatters: [FilteringTextInputFormatter.allow(RegExp(r'[A-Za-z0-9/-]')), LengthLimitingTextInputFormatter(12)],
        onChanged: session.setCallsign,
      ),
      if (session.open)
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            OutlinedButton(
              onPressed: () {
                Navigator.pop(context);
                session.disconnect();
              },
              child: const Text('Change login details'),
            ),
            const Text('Disconnects first', style: TextStyle(color: Palette.soft, fontSize: 12)),
          ],
        ),
      if (session.remember && session.hasPassword)
        Align(
          alignment: Alignment.centerLeft,
          child: TextButton(style: TextButton.styleFrom(padding: EdgeInsets.zero), onPressed: session.forgetPassword, child: const Text('Forget the saved password')),
        ),
    ];
  }

  List<Widget> _talkButton() => [
        SwitchListTile(
          key: const Key('hold'),
          contentPadding: EdgeInsets.zero,
          title: Text('Hold to talk: ${session.latch ? 'off' : 'on'}', style: const TextStyle(fontWeight: FontWeight.w600)),
          value: !session.latch,
          onChanged: (hold) => session.setLatch(!hold),
        ),
        _meaning('On', 'You transmit only while you hold down the talk button or the space bar. Let go to listen.', !session.latch),
        _meaning('Off', 'Press once to start transmitting and press again to stop. Switching to another window, opening settings and the 60 second limit also stop it.', session.latch),
      ];

  Widget _meaning(String name, String text, bool chosen) => Container(
        padding: const EdgeInsets.all(10),
        decoration: BoxDecoration(color: chosen ? Palette.blueWash : Palette.side, borderRadius: BorderRadius.circular(3)),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            SizedBox(width: 40, child: Text(name, style: const TextStyle(fontWeight: FontWeight.w700))),
            Expanded(child: Text(text)),
          ],
        ),
      );
}
