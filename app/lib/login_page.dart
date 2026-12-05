import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'main.dart';
import 'session.dart';
import 'settings.dart';
import 'theme.dart';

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
  final _password = TextEditingController();
  late final _callsign = TextEditingController(text: widget.session.callsign);
  late bool _remember = widget.session.remember;
  late bool _record = widget.session.record;

  @override
  void dispose() {
    _id.dispose();
    _groups.dispose();
    _password.dispose();
    _callsign.dispose();
    super.dispose();
  }

  /// Whether the password saved or already typed will do.
  bool get _known => widget.session.hasPassword && _id.text == '${widget.session.id}';

  void _connect() {
    if (!_form.currentState!.validate()) return;
    widget.session.setCallsign(_callsign.text);
    widget.session.connect(
      id: int.parse(_id.text),
      password: _password.text,
      groups: parseGroups(_groups.text)!,
      talk: widget.session.talkGroup,
      record: _record,
      remember: _remember,
    );
  }

  @override
  Widget build(BuildContext context) {
    final session = widget.session;
    return Scaffold(
      appBar: TopBar(trailing: [SettingsButton(session)]),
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
                  const Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text('Log in', style: TextStyle(fontSize: 24, fontWeight: FontWeight.w700)),
                      Text('To FreeSTAR TetraX, tetra.freestar.network', style: TextStyle(color: Palette.soft)),
                      Text('Shackline is independent and not affiliated with them.', style: TextStyle(color: Palette.soft, fontSize: 12)),
                    ],
                  ),
                  if (session.error != null)
                    Container(
                      padding: const EdgeInsets.all(12),
                      decoration: BoxDecoration(color: Palette.redWash, border: Border.all(color: Palette.red), borderRadius: BorderRadius.circular(3)),
                      child: Text(session.error!),
                    ),
                  TextFormField(
                    key: const Key('id'),
                    controller: _id,
                    style: mono.copyWith(fontSize: 18),
                    decoration: boxed('DMR ID', helper: '7 digits, no suffix'),
                    keyboardType: TextInputType.number,
                    inputFormatters: [FilteringTextInputFormatter.digitsOnly, LengthLimitingTextInputFormatter(7)],
                    onChanged: (_) => setState(() {}),
                    validator: (v) => v != null && v.length == 7 && !v.startsWith('0') ? null : 'Enter your 7 digit DMR ID',
                  ),
                  TextFormField(
                    key: const Key('callsign'),
                    controller: _callsign,
                    style: mono.copyWith(fontSize: 16),
                    decoration: boxed('Callsign', helper: 'Optional; found from your ID if the list has it'),
                    textCapitalization: TextCapitalization.characters,
                    inputFormatters: [FilteringTextInputFormatter.allow(RegExp(r'[A-Za-z0-9/-]')), LengthLimitingTextInputFormatter(12)],
                  ),
                  TextFormField(
                    key: const Key('password'),
                    controller: _password,
                    decoration: boxed('TetraX password', helper: _known ? 'Leave empty to use the one you gave before' : null),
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
                    decoration: boxed('Talkgroups', helper: 'Numbers separated by commas; 9990 is the parrot'),
                    onFieldSubmitted: (_) => _connect(),
                    validator: (v) => parseGroups(v ?? '') == null ? 'Talkgroups are numbers from 1 to 16777215' : null,
                  ),
                  Column(
                    children: [
                      _option('Remember the password', "Kept in the system's secure store. Shackline then connects as it starts.", _remember, (v) => _remember = v),
                      _option('Save calls I hear', 'In Shackline-recordings in your user folder', _record, (v) => _record = v),
                    ],
                  ),
                  FilledButton(
                    style: FilledButton.styleFrom(backgroundColor: Palette.text, minimumSize: const Size.fromHeight(48)),
                    onPressed: _connect,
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

  Widget _option(String title, String detail, bool value, void Function(bool) set) => CheckboxListTile(
        title: Text(title),
        subtitle: Text(detail, style: const TextStyle(color: Palette.soft, fontSize: 12)),
        value: value,
        dense: true,
        contentPadding: EdgeInsets.zero,
        controlAffinity: ListTileControlAffinity.leading,
        onChanged: (v) => setState(() => set(v ?? false)),
      );
}
