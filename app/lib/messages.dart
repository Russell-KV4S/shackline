/// The text message panel.
library;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'session.dart';
import 'stations.dart';
import 'theme.dart';

/// The message being written. Kept by the screen, so that hiding the panel
/// does not lose it.
class Compose extends ChangeNotifier {
  final to = TextEditingController();
  final text = TextEditingController();

  /// [to] is a talkgroup.
  bool group = false;

  void setGroup(bool value) {
    if (value == group) return;
    group = value;
    // A station's number is not a talkgroup's.
    to.clear();
    notifyListeners();
  }

  void address(int number, {required bool group}) {
    this.group = group;
    to.text = '$number';
    notifyListeners();
  }

  @override
  void dispose() {
    to.dispose();
    text.dispose();
    super.dispose();
  }
}

class MessagePanel extends StatelessWidget {
  const MessagePanel(this.session, this.compose, {super.key, required this.onClose});

  final Session session;
  final Compose compose;
  final VoidCallback onClose;

  int? get _number {
    if (compose.group) {
      final n = int.tryParse(compose.to.text);
      return n != null && n >= 1 && n <= 0xffffff ? n : null;
    }
    final n = session.resolve(compose.to.text);
    return n != session.id ? n : null;
  }

  bool get _ready => session.online && _number != null && compose.text.text.trim().isNotEmpty;

  void _send() {
    if (!_ready) return;
    session.sendText(_number!, compose.text.text, group: compose.group);
    compose.text.clear();
  }

  @override
  Widget build(BuildContext context) {
    return Material(
      color: Palette.side,
      child: DecoratedBox(
        position: DecorationPosition.foreground,
        decoration: const BoxDecoration(border: Border(left: BorderSide(color: Palette.rule))),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 4, 4, 4),
              child: Row(
                children: [
                  const Expanded(child: Text('Messages', style: TextStyle(fontSize: 16, fontWeight: FontWeight.w700))),
                  IconButton(icon: const Icon(Icons.close, size: 18), tooltip: 'Close messages', onPressed: onClose),
                ],
              ),
            ),
            const Divider(height: 1, color: Palette.rule),
            Expanded(child: _list()),
            const Divider(height: 1, color: Palette.edge),
            ListenableBuilder(listenable: Listenable.merge([compose, compose.to, compose.text]), builder: (context, _) => _writer()),
          ],
        ),
      ),
    );
  }

  Widget _list() {
    final texts = session.texts;
    if (texts.isEmpty) {
      return const Padding(
        padding: EdgeInsets.all(16),
        child: Align(
          alignment: Alignment.topLeft,
          child: Text('No messages yet. They show here and are kept until you close Shackline.', style: TextStyle(color: Palette.soft)),
        ),
      );
    }
    return SelectionArea(
      child: ListView.builder(
        reverse: true,
        padding: const EdgeInsets.all(10),
        itemCount: texts.length,
        itemBuilder: (context, i) => _entry(texts[texts.length - 1 - i]),
      ),
    );
  }

  static String _time(DateTime t) => '${'${t.hour}'.padLeft(2, '0')}:${'${t.minute}'.padLeft(2, '0')}';

  Widget _entry(TextMessage m) {
    final station = m.mine && m.group ? null : session.who(m.other);
    final other = m.mine && m.group ? 'TG ${m.other}' : (m.other == 0 ? 'Unknown' : session.label(m.other));
    final who = m.mine ? 'You to $other' : '$other${m.group ? ' on TG ${m.to}' : ''}';
    final state = switch (m.state) {
      TextState.received => null,
      TextState.sending => 'Sending',
      TextState.sent => 'Sent',
      TextState.delivered => 'Delivered',
      TextState.failed => 'Not delivered: ${m.why ?? 'no reason given'}',
    };
    return Container(
      margin: EdgeInsets.only(bottom: 8, left: m.mine ? 24 : 0, right: m.mine ? 0 : 24),
      padding: const EdgeInsets.fromLTRB(10, 6, 10, 8),
      decoration: BoxDecoration(color: m.mine ? Palette.blueWash : Palette.page, border: Border.all(color: Palette.rule), borderRadius: BorderRadius.circular(4)),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: 3,
        children: [
          Row(
            children: [
              Expanded(child: Text(who, style: mono.copyWith(fontSize: 13, fontWeight: FontWeight.w700))),
              Text(_time(m.time), style: mono.copyWith(fontSize: 12, color: Palette.soft)),
            ],
          ),
          if (station != null) Text(identity(station)!, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 12, color: Palette.soft)),
          m.text == null
              ? const Text('In a form Shackline cannot read. The log shows its contents.', style: TextStyle(color: Palette.soft, fontStyle: FontStyle.italic))
              : Text(m.text!),
          if (state != null) Text(state, style: TextStyle(fontSize: 12, color: m.state == TextState.failed ? Palette.red : Palette.soft)),
          if (!m.mine && m.other != 0)
            Align(
              alignment: Alignment.centerRight,
              child: InkWell(
                onTap: () => compose.address(m.group ? m.to : m.other, group: m.group),
                child: const Padding(padding: EdgeInsets.symmetric(horizontal: 6, vertical: 2), child: Text('Reply', style: TextStyle(color: Palette.blue, fontWeight: FontWeight.w600))),
              ),
            ),
        ],
      ),
    );
  }

  Widget _kind(String label, bool group) {
    final on = compose.group == group;
    return Expanded(
      child: OutlinedButton(
        style: OutlinedButton.styleFrom(
          minimumSize: const Size(64, 34),
          backgroundColor: on ? Palette.text : Palette.page,
          foregroundColor: on ? Palette.page : Palette.text,
        ),
        onPressed: () => compose.setGroup(group),
        child: Semantics(selected: on, child: Text(label)),
      ),
    );
  }

  Widget _writer() {
    return Padding(
      padding: const EdgeInsets.all(12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: 8,
        children: [
          Row(spacing: 6, children: [_kind('Station', false), _kind('Talkgroup', true)]),
          if (compose.group)
            TextField(
              key: const Key('text-to'),
              controller: compose.to,
              style: mono.copyWith(fontSize: 15),
              decoration: boxed('To talkgroup'),
              keyboardType: TextInputType.number,
              inputFormatters: [FilteringTextInputFormatter.digitsOnly, LengthLimitingTextInputFormatter(8)],
              onTapOutside: (_) => FocusManager.instance.primaryFocus?.unfocus(),
            )
          else
            StationField(session, compose.to, fieldKey: const Key('text-to'), label: 'To ID or callsign'),
          TextField(
            key: const Key('text'),
            controller: compose.text,
            decoration: boxed('Message', helper: session.online ? 'Enter sends' : 'Not connected'),
            textInputAction: TextInputAction.send,
            inputFormatters: [LengthLimitingTextInputFormatter(Session.longestText)],
            onSubmitted: (_) => _send(),
            onTapOutside: (_) => FocusManager.instance.primaryFocus?.unfocus(),
          ),
          FilledButton(
            style: FilledButton.styleFrom(backgroundColor: Palette.text),
            onPressed: _ready ? _send : null,
            child: const Text('Send message'),
          ),
        ],
      ),
    );
  }
}
