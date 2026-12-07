import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'main.dart';
import 'recordings.dart';
import 'session.dart';
import 'settings.dart';
import 'theme.dart';
import 'updates.dart';

class LoginPage extends StatefulWidget {
  const LoginPage(this.session, {super.key});

  final Session session;

  @override
  State<LoginPage> createState() => _LoginPageState();
}

class _LoginPageState extends State<LoginPage> {
  final _form = GlobalKey<FormState>();
  late final _id = TextEditingController(text: widget.session.id == 0 ? '' : '${widget.session.id}');
  late final _groups = TextEditingController(text: widget.session.groups.join(', '));
  late final _essid = TextEditingController(text: widget.session.essid == 0 ? '' : '${widget.session.essid}'.padLeft(2, '0'));
  final _password = TextEditingController();
  late final _callsign = TextEditingController(text: widget.session.callsign);
  late bool _remember = widget.session.remember;
  late String _seenCallsign = widget.session.callsign;
  late bool _seenHasPassword = widget.session.hasPassword;

  @override
  void initState() {
    super.initState();
    widget.session.addListener(_syncFromSettings);
  }

  @override
  void dispose() {
    widget.session.removeListener(_syncFromSettings);
    _id.dispose();
    _essid.dispose();
    _groups.dispose();
    _password.dispose();
    _callsign.dispose();
    super.dispose();
  }

  void _syncFromSettings() {
    if (!mounted) return;
    final s = widget.session;
    var changed = false;
    if (s.callsign != _seenCallsign) {
      _seenCallsign = s.callsign;
      _callsign.text = s.callsign;
    }
    if (s.hasPassword != _seenHasPassword) {
      _seenHasPassword = s.hasPassword;
      if (!s.hasPassword && !s.remember && _remember) {
        _remember = false;
        changed = true;
      }
    }
    if (changed) setState(() {});
  }

  /// Whether the password saved or already typed will do.
  bool get _known => widget.session.hasPassword && _id.text == '${widget.session.id}';

  void _connect() {
    if (!widget.session.voice.ready) return;
    if (!_form.currentState!.validate()) return;
    widget.session.setCallsign(_callsign.text);
    widget.session.connect(
      id: int.parse(_id.text),
      essid: int.tryParse(_essid.text) ?? 0,
      password: _password.text,
      groups: parseGroups(_groups.text)!,
      talk: widget.session.talkGroup,
      remember: _remember,
    );
  }

  @override
  Widget build(BuildContext context) {
    final session = widget.session;
    return Scaffold(
      appBar: TopBar(trailing: [RecordingsButton(session), SettingsButton(session)]),
      body: Align(
        alignment: Alignment.topCenter,
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(24),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 440),
            child: Form(
              key: _form,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: 18,
                children: [
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text('Log in', style: TextStyle(fontSize: 24, fontWeight: FontWeight.w700)),
                      Text('To FreeSTAR TetraX, tetra.freestar.network', style: TextStyle(color: context.colours.soft)),
                      Text('Shackline is independent and not affiliated with them.', style: TextStyle(color: context.colours.soft, fontSize: 12)),
                    ],
                  ),
                  if (session.updates.newer != null) UpdateNotice(session),
                  if (!session.voice.ready) _voice(session),
                  if (session.error != null)
                    Container(
                      padding: const EdgeInsets.all(12),
                      decoration: BoxDecoration(color: context.colours.redWash, border: Border.all(color: context.colours.red), borderRadius: BorderRadius.circular(3)),
                      child: Text(session.error!),
                    ),
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    spacing: 10,
                    children: [
                      Expanded(
                        child: TextFormField(
                          key: const Key('id'),
                          controller: _id,
                          style: mono.copyWith(fontSize: 18),
                          decoration: boxed(context, 'DMR ID', helper: '7 digits'),
                          keyboardType: TextInputType.number,
                          inputFormatters: [FilteringTextInputFormatter.digitsOnly, LengthLimitingTextInputFormatter(7)],
                          onChanged: (_) => setState(() {}),
                          validator: (v) => v != null && v.length == 7 && !v.startsWith('0') ? null : 'Enter your 7 digit DMR ID',
                        ),
                      ),
                      SizedBox(
                        width: 132,
                        child: TextFormField(
                          key: const Key('essid'),
                          controller: _essid,
                          style: mono.copyWith(fontSize: 18),
                          decoration: boxed(context, 'ESSID', helper: 'Optional, 01-99'),
                          keyboardType: TextInputType.number,
                          inputFormatters: [FilteringTextInputFormatter.digitsOnly, LengthLimitingTextInputFormatter(2)],
                          validator: (v) => (v ?? '').isEmpty || int.parse(v!) > 0 ? null : '01 to 99',
                        ),
                      ),
                    ],
                  ),
                  TextFormField(
                    key: const Key('callsign'),
                    controller: _callsign,
                    style: mono.copyWith(fontSize: 16),
                    decoration: boxed(context, 'Callsign', helper: 'Optional; found from your ID if the list has it'),
                    textCapitalization: TextCapitalization.characters,
                    inputFormatters: [FilteringTextInputFormatter.allow(RegExp(r'[A-Za-z0-9/-]')), LengthLimitingTextInputFormatter(12)],
                  ),
                  TextFormField(
                    key: const Key('password'),
                    controller: _password,
                    decoration: boxed(context, 'TetraX password', helper: _known ? 'Leave empty to use the one you gave before' : null),
                    obscureText: true,
                    enableSuggestions: false,
                    autocorrect: false,
                    onFieldSubmitted: (_) => _connect(),
                    validator: (v) => (v ?? '').isNotEmpty || _known ? null : 'Enter the password',
                  ),
                  TextFormField(
                    key: const Key('groups'),
                    controller: _groups,
                    style: mono.copyWith(fontSize: 16),
                    decoration: boxed(context, 'Talkgroups', helper: 'Numbers separated by commas; 9990 is the parrot'),
                    onFieldSubmitted: (_) => _connect(),
                    validator: (v) => parseGroups(v ?? '') == null ? 'Talkgroups are numbers from 1 to 16777215' : null,
                  ),
                  _option('Remember the password', "Kept in the system's secure store. Shackline then connects as it starts.", _remember, (v) => _remember = v),
                  FilledButton(
                    style: FilledButton.styleFrom(backgroundColor: context.colours.strong, foregroundColor: context.colours.onStrong, minimumSize: const Size.fromHeight(48), disabledBackgroundColor: context.colours.rule, disabledForegroundColor: context.colours.soft),
                    onPressed: session.voice.ready ? _connect : null,
                    child: const Text('Connect'),
                  ),
                  if (session.remember && session.hasPassword)
                    TextButton(
                      onPressed: () {
                        session.forgetPassword();
                        setState(() => _remember = false);
                      },
                      child: const Text('Forget the saved password'),
                    ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }

  static const _steps = {
    'compiler': 'Fetching the compiler…',
    'source': "Fetching ETSI's codec…",
    'building': 'Building the codec…',
    'checking': 'Checking it…',
  };

  /// Shown until the codec is on this computer. Nothing can be heard or said before.
  Widget _voice(Session session) {
    final voice = session.voice;
    return Container(
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(color: context.colours.accentWash, border: Border.all(color: context.colours.accent), borderRadius: BorderRadius.circular(4)),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: 10,
        children: [
          const Text('Set up voice first', style: TextStyle(fontSize: 16, fontWeight: FontWeight.w700)),
          const Text(
            "TETRA speech needs ETSI's codec, which Shackline may not include. This fetches it from etsi.org, "
            'with the small TinyCC compiler from savannah.gnu.org (about 1.3 MB together), and builds it on this computer. '
            'It is needed once.',
          ),
          Text("The codec is ETSI's and stays under ETSI's terms. Do not pass the built file on.", style: TextStyle(color: context.colours.soft, fontSize: 12)),
          if (voice.problem != null) Text('That did not work: ${voice.problem}', style: TextStyle(color: context.colours.red)),
          if (voice.busy != null) ...[
            Text(_steps[voice.busy] ?? 'Working…'),
            LinearProgressIndicator(color: context.colours.accent, backgroundColor: context.colours.rule),
          ] else
            FilledButton(
              style: FilledButton.styleFrom(backgroundColor: context.colours.accent, minimumSize: const Size.fromHeight(44)),
              onPressed: session.setUpVoice,
              child: Text(voice.problem == null ? 'Set up voice' : 'Try again'),
            ),
        ],
      ),
    );
  }

  Widget _option(String title, String detail, bool value, void Function(bool) set) => CheckboxListTile(
        title: Text(title),
        subtitle: Text(detail, style: TextStyle(color: context.colours.soft, fontSize: 12)),
        value: value,
        dense: true,
        contentPadding: EdgeInsets.zero,
        controlAffinity: ListTileControlAffinity.leading,
        onChanged: (v) => setState(() => set(v ?? false)),
      );
}
