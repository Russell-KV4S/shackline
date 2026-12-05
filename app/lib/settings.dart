/// The settings screen.
library;

import 'dart:io';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'recordings.dart';
import 'session.dart';
import 'theme.dart';
import 'updates.dart';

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
        color: context.colours.onBar,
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
  final _file = TextEditingController(text: _downloaded());

  Session get session => widget.session;

  /// Where a browser would have put the list.
  static String _downloaded() {
    final home = Platform.environment['USERPROFILE'] ?? Platform.environment['HOME'];
    return home == null ? 'user.csv' : [home, 'Downloads', 'user.csv'].join(Platform.pathSeparator);
  }

  @override
  void initState() {
    super.initState();
    session.addListener(_watch);
  }

  @override
  void dispose() {
    session.removeListener(_watch);
    _callsign.dispose();
    _file.dispose();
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
        leading: IconButton(icon: const Icon(Icons.arrow_back), color: context.colours.onBar, tooltip: 'Back', onPressed: () => Navigator.pop(context)),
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
                  _section('Support Shackline', _support()),
                  _section('Login', _login()),
                  _section('Talk button', _talkButton()),
                  _section('Appearance', _appearance()),
                  _section('Recordings', _recordings()),
                  _section('Callsigns', _callsigns()),
                  _section('Updates', _updates()),
                  _section('About', [
                    Text('Shackline is an independent program that works with FreeSTAR TetraX. It is not affiliated with or endorsed by FreeSTAR, TetraX or TetraPack.'),
                    Text('Names and callsigns come from the RadioID.net list of registered users.'),
                    Text("Its own code is licensed GPL-3.0. Speech uses ETSI's TETRA codec, which is not part of Shackline: it is built on this computer.", style: TextStyle(color: context.colours.soft, fontSize: 13)),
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
            color: context.colours.page,
            shape: RoundedRectangleBorder(side: BorderSide(color: context.colours.rule), borderRadius: BorderRadius.circular(4)),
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
          SizedBox(width: 110, child: Text(name, style: TextStyle(color: context.colours.soft))),
          Expanded(child: Text(value, style: const TextStyle(fontWeight: FontWeight.w600))),
        ],
      );

  /// Why the support page could not be opened.
  String? _supportProblem;

  Future<void> _openSupport() async {
    String? problem;
    try {
      await session.browse(Session.supportPage);
    } catch (e) {
      problem = 'Could not open your browser: $e';
    }
    if (mounted) setState(() => _supportProblem = problem);
  }

  List<Widget> _support() => [
        const Text("Shackline is a free, open source ham radio project that I build in my spare time. If you're enjoying it, a coffee helps keep it going. It's completely optional, and every feature is yours either way. 73!"),
        Center(
          child: Semantics(
            button: true,
            label: 'Buy me a coffee',
            child: Tooltip(
              message: 'Opens your browser',
              excludeFromSemantics: true,
              child: InkWell(
                key: const Key('coffee'),
                borderRadius: BorderRadius.circular(10),
                onTap: _openSupport,
                child: Image.asset('assets/buy-me-a-coffee.png', width: 218, height: 61, filterQuality: FilterQuality.medium, excludeFromSemantics: true),
              ),
            ),
          ),
        ),
        SelectableText(Session.supportPage, textAlign: TextAlign.center, style: TextStyle(color: context.colours.soft, fontSize: 12)),
        if (_supportProblem != null) Text(_supportProblem!, style: TextStyle(color: context.colours.red)),
      ];

  List<Widget> _login() {
    final known = session.id != 0;
    return [
      if (!known)
        const Text('Enter your DMR ID and password on the login screen.')
      else ...[
        _fact('DMR ID', '${session.id}'),
        if (session.essid != 0) _fact('ESSID', '${session.essid}'.padLeft(2, '0')),
        _fact('Network', 'FreeSTAR TetraX, tetra.freestar.network'),
        _fact('Talkgroups', session.groups.isEmpty ? 'None' : session.groups.join(', ')),
        _fact('Password', session.remember && session.hasPassword ? 'Saved in the secure store on this computer' : 'Not saved; asked for at the next start'),
      ],
      TextField(
        key: const Key('settings-callsign'),
        controller: _callsign,
        style: mono.copyWith(fontSize: 16),
        decoration: boxed(context, 'Callsign', helper: 'Shown beside your ID; if empty, the one listed for it. Not sent to the network.'),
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
            Text('Disconnects first', style: TextStyle(color: context.colours.soft, fontSize: 12)),
          ],
        ),
      if (session.remember && session.hasPassword)
        Align(
          alignment: Alignment.centerLeft,
          child: TextButton(style: TextButton.styleFrom(padding: EdgeInsets.zero), onPressed: session.forgetPassword, child: const Text('Forget the saved password')),
        ),
    ];
  }

  List<Widget> _appearance() {
    final chosen = palettes.containsKey(session.theme.value) ? session.theme.value : systemTheme;
    return [
      Wrap(
        spacing: 8,
        runSpacing: 8,
        children: [
          _theme(systemTheme, 'Follow system', const [lightPalette, darkPalette], chosen),
          for (final MapEntry(:key, value: (name, palette)) in palettes.entries) _theme(key, name, [palette], chosen),
        ],
      ),
      Text(
        chosen == systemTheme ? 'Light or dark, as this computer is set.' : 'Choose Follow system to go with this computer again.',
        style: TextStyle(color: context.colours.soft, fontSize: 12),
      ),
    ];
  }

  /// A theme to pick, shown in its own colours: both of them for following the system.
  Widget _theme(String id, String name, List<Palette> shown, String chosen) {
    final on = id == chosen;
    final p = context.colours;
    return Semantics(
      button: true,
      selected: on,
      child: Material(
        color: on ? p.accentWash : p.page,
        shape: RoundedRectangleBorder(side: BorderSide(color: on ? p.accent : p.edge, width: on ? 2 : 1), borderRadius: BorderRadius.circular(4)),
        child: InkWell(
          key: Key('theme-$id'),
          onTap: () => session.setTheme(id),
          child: SizedBox(
            width: 150,
            child: Padding(
              padding: const EdgeInsets.all(8),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: 6,
                children: [
                  ExcludeSemantics(child: SizedBox(height: 34, child: Row(children: [for (final s in shown) Expanded(child: _swatch(s))]))),
                  Row(
                    spacing: 4,
                    children: [
                      Expanded(child: Text(name, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w600))),
                      if (on) Icon(Icons.check, size: 14, color: p.accent),
                    ],
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }

  /// The app in miniature: the top bar, then text, a chosen thing and a button.
  static Widget _swatch(Palette p) {
    Widget mark(Color colour, double width) => Container(width: width, height: 5, color: colour);
    return DecoratedBox(
      position: DecorationPosition.foreground,
      decoration: BoxDecoration(border: Border.all(color: p.edge)),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(height: 9, color: p.bar),
          Expanded(
            child: ColoredBox(
              color: p.page,
              child: Row(mainAxisAlignment: MainAxisAlignment.spaceEvenly, children: [mark(p.text, 14), mark(p.accent, 10), mark(p.strong, 14)]),
            ),
          ),
        ],
      ),
    );
  }

  /// Fewer means deleting at once, so that is asked first.
  Future<void> _keep(int most) async {
    final over = session.recordings.length - most;
    if (over > 0) {
      final sure = await showDialog<bool>(
        context: context,
        builder: (context) => AlertDialog(
          title: Text('Keep only $most recordings?'),
          content: Text('The oldest $over will be deleted.'),
          actions: [
            TextButton(onPressed: () => Navigator.pop(context, false), child: const Text('Cancel')),
            FilledButton(onPressed: () => Navigator.pop(context, true), child: const Text('Delete them')),
          ],
        ),
      );
      if (sure != true || !mounted) return;
    }
    session.setRecordingsMost(most);
  }

  List<Widget> _recordings() {
    final choices = {25, 50, 100, 200, session.recordingsMost}.toList()..sort();
    final bytes = session.recordings.fold(0, (t, r) => t + r.size);
    return [
      SwitchListTile(
        key: const Key('saving'),
        contentPadding: EdgeInsets.zero,
        title: const Text('Save what I hear and send', style: TextStyle(fontWeight: FontWeight.w600)),
        subtitle: Text('So you can replay it. Kept on this computer only.', style: TextStyle(color: context.colours.soft, fontSize: 12)),
        value: session.saving,
        onChanged: session.setSaving,
      ),
      Row(
        spacing: 12,
        children: [
          const Text('Keep the newest'),
          DropdownButton<int>(
            key: const Key('keep'),
            value: session.recordingsMost,
            items: [for (final n in choices) DropdownMenuItem(value: n, child: Text('$n'))],
            onChanged: (n) {
              if (n != null && n != session.recordingsMost) _keep(n);
            },
          ),
        ],
      ),
      Text('Now ${session.recordings.length}, using ${sizeText(bytes)}.', style: const TextStyle(fontWeight: FontWeight.w600)),
      if (session.recordingsFolder.isNotEmpty) SelectableText(session.recordingsFolder, style: mono.copyWith(fontSize: 12, color: context.colours.soft)),
      Align(
        alignment: Alignment.centerLeft,
        child: OutlinedButton(onPressed: () => openRecordings(context, session), child: const Text('Open recordings')),
      ),
    ];
  }

  static String _count(int n) {
    final digits = '$n';
    return [for (var i = 0; i < digits.length; i++) '${i > 0 && (digits.length - i) % 3 == 0 ? ',' : ''}${digits[i]}'].join();
  }

  static String _date(DateTime t) => '${t.year}-${'${t.month}'.padLeft(2, '0')}-${'${t.day}'.padLeft(2, '0')}';

  List<Widget> _callsigns() {
    final list = session.listing;
    final busy = list.busy != null;
    final standing = switch (list.busy) {
      'downloading' => 'Downloading the list. This can take a minute.',
      'importing' => 'Reading the file.',
      'loading' => 'Reading the list.',
      _ when list.count == 0 => 'No list yet, so stations show as numbers.',
      _ => '${_count(list.count)} IDs listed${list.updated == null ? '' : ', saved ${_date(list.updated!)}'}.',
    };
    return [
      const Text('Shows who each DMR ID belongs to, using the RadioID.net list. The whole list is kept on this computer, so the IDs you hear are not sent to anyone.'),
      Text(standing, style: const TextStyle(fontWeight: FontWeight.w600)),
      if (list.problem != null) Text('Last attempt failed: ${list.problem}', style: TextStyle(color: context.colours.red)),
      Align(
        alignment: Alignment.centerLeft,
        child: OutlinedButton(onPressed: busy ? null : session.updateList, child: const Text('Update now')),
      ),
      SwitchListTile(
        key: const Key('list-auto'),
        contentPadding: EdgeInsets.zero,
        title: const Text('Update by itself', style: TextStyle(fontWeight: FontWeight.w600)),
        subtitle: Text('When Shackline starts, if the list is over a week old', style: TextStyle(color: context.colours.soft, fontSize: 12)),
        value: list.auto,
        onChanged: session.setListAuto,
      ),
      Text('If the download fails, get user.csv from radioid.net in your web browser and import it here.', style: TextStyle(color: context.colours.soft, fontSize: 13)),
      TextField(
        key: const Key('list-file'),
        controller: _file,
        style: mono.copyWith(fontSize: 13),
        decoration: boxed(context, 'File to import'),
      ),
      Align(
        alignment: Alignment.centerLeft,
        child: OutlinedButton(onPressed: busy ? null : () => session.importList(_file.text), child: const Text('Import file')),
      ),
    ];
  }

  List<Widget> _updates() {
    final u = session.updates;
    final standing = switch (u.busy) {
      'checking' => 'Looking for a newer release…',
      _ when u.checked && u.newer == null => 'This is the latest release.',
      _ => null,
    };
    return [
      _fact('Version', u.version),
      if (standing != null) Text(standing),
      if (u.newer != null) UpdateOffer(session),
      if (u.newer == null && u.problem != null) Text('Last attempt failed: ${u.problem}', style: TextStyle(color: context.colours.red)),
      Align(
        alignment: Alignment.centerLeft,
        child: OutlinedButton(onPressed: u.busy == null ? session.checkForUpdate : null, child: const Text('Check now')),
      ),
      SwitchListTile(
        key: const Key('update-auto'),
        contentPadding: EdgeInsets.zero,
        title: const Text('Look for updates by itself', style: TextStyle(fontWeight: FontWeight.w600)),
        subtitle: Text('Asks GitHub when Shackline starts and once a day. Nothing is installed until you press Update.', style: TextStyle(color: context.colours.soft, fontSize: 12)),
        value: u.auto,
        onChanged: session.setUpdateAuto,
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
        _meaning('Off', 'Press once to start transmitting and press again to stop. Switching to another window, opening settings and the time limit also stop it.', session.latch),
        Row(
          spacing: 12,
          children: [
            const Text('Time limit'),
            DropdownButton<int>(
              key: const Key('timeout'),
              value: session.timeout,
              items: [for (final n in {...Session.timeouts, session.timeout}.toList()..sort()) DropdownMenuItem(value: n, child: Text('$n seconds'))],
              onChanged: (n) {
                if (n != null) session.setTimeLimit(n);
              },
            ),
          ],
        ),
        Text(
          'A transmission stops by itself after this long. The talk button counts down. The network may have a limit of its own. A full duplex call is not timed by this.',
          style: TextStyle(color: context.colours.soft, fontSize: 12),
        ),
      ];

  Widget _meaning(String name, String text, bool chosen) => Container(
        padding: const EdgeInsets.all(10),
        decoration: BoxDecoration(color: chosen ? context.colours.accentWash : context.colours.side, borderRadius: BorderRadius.circular(3)),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            SizedBox(width: 40, child: Text(name, style: const TextStyle(fontWeight: FontWeight.w700))),
            Expanded(child: Text(text)),
          ],
        ),
      );
}
