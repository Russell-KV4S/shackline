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
      color: context.colours.side,
      child: DecoratedBox(
        position: DecorationPosition.foreground,
        decoration: BoxDecoration(border: Border(left: BorderSide(color: context.colours.rule))),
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
            Divider(height: 1, color: context.colours.rule),
            Expanded(child: _list(context)),
            Divider(height: 1, color: context.colours.edge),
            ListenableBuilder(listenable: Listenable.merge([compose, compose.to, compose.text]), builder: (context, _) => _writer(context)),
          ],
        ),
      ),
    );
  }

  Widget _list(BuildContext context) {
    final texts = session.texts;
    if (texts.isEmpty) {
      return Padding(
        padding: EdgeInsets.all(16),
        child: Align(
          alignment: Alignment.topLeft,
          child: Text('No messages yet. They show here and are kept until you close Shackline.', style: TextStyle(color: context.colours.soft)),
        ),
      );
    }
    return SelectionArea(
      child: ListView.builder(
        reverse: true,
        padding: const EdgeInsets.all(10),
        itemCount: texts.length,
        itemBuilder: (context, i) => _entry(context, texts[texts.length - 1 - i]),
      ),
    );
  }

  static String _time(DateTime t) => '${'${t.hour}'.padLeft(2, '0')}:${'${t.minute}'.padLeft(2, '0')}';

  Widget _entry(BuildContext context, TextMessage m) {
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
      decoration: BoxDecoration(color: m.mine ? context.colours.accentWash : context.colours.page, border: Border.all(color: context.colours.rule), borderRadius: BorderRadius.circular(4)),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: 3,
        children: [
          Row(
            children: [
              Expanded(child: Text(who, style: mono.copyWith(fontSize: 13, fontWeight: FontWeight.w700))),
              Text(_time(m.time), style: mono.copyWith(fontSize: 12, color: context.colours.soft)),
            ],
          ),
          if (station != null) Text(identity(station)!, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 12, color: context.colours.soft)),
          m.text == null
              ? Text('In a form Shackline cannot read. The log shows its contents.', style: TextStyle(color: context.colours.soft, fontStyle: FontStyle.italic))
              : Text(m.text!),
          if (state != null) Text(state, style: TextStyle(fontSize: 12, color: m.state == TextState.failed ? context.colours.red : context.colours.soft)),
          if (!m.mine && (m.group ? m.to : m.other) != 0)
            Align(
              alignment: Alignment.centerRight,
              child: InkWell(
                onTap: () => compose.address(m.group ? m.to : m.other, group: m.group),
                child: Padding(padding: EdgeInsets.symmetric(horizontal: 6, vertical: 2), child: Text('Reply', style: TextStyle(color: context.colours.accent, fontWeight: FontWeight.w600))),
              ),
            ),
        ],
      ),
    );
  }

  Widget _kind(BuildContext context, String label, bool group) {
    final on = compose.group == group;
    return Expanded(
      child: OutlinedButton(
        style: OutlinedButton.styleFrom(
          minimumSize: const Size(64, 34),
          backgroundColor: on ? context.colours.strong : context.colours.page,
          foregroundColor: on ? context.colours.onStrong : context.colours.text,
        ),
        onPressed: () => compose.setGroup(group),
        child: Semantics(selected: on, child: Text(label)),
      ),
    );
  }

  /// Stations recently worked or heard, to pick from instead of typing, each
  /// marked with whether the server says it is on now.
  Widget _recent(BuildContext context) {
    final ids = session.recentStations;
    if (ids.isEmpty) return const SizedBox.shrink();
    final soft = TextStyle(fontSize: 12, color: context.colours.soft);
    return Column(
      key: const Key('recent-stations'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Tooltip(
          message: 'A filled dot means the server says the station is on now; an empty one, not on. No dot: not known. '
              'While this panel is open Shackline asks the server about these once a minute. Nothing is sent on air.',
          child: Text(session.online ? 'Recent stations' : 'Recent stations (connect to see who is on)', style: soft),
        ),
        ConstrainedBox(
          constraints: const BoxConstraints(maxHeight: 160),
          child: SingleChildScrollView(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                for (final i in ids)
                  Material(
                    color: context.colours.page,
                    shape: Border(bottom: BorderSide(color: context.colours.rule)),
                    child: InkWell(
                      key: Key('recent-$i'),
                      onTap: () => compose.address(i, group: false),
                      child: Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                        child: Row(
                          spacing: 8,
                          children: [
                            PresenceMark(session.isOn(i)),
                            Flexible(child: Text(session.label(i), maxLines: 1, overflow: TextOverflow.ellipsis, style: mono.copyWith(fontSize: 13, fontWeight: FontWeight.w700))),
                            Expanded(
                              child: Text(
                                [if (session.who(i)?.name case final n? when n.isNotEmpty) n, if (session.label(i) != '$i') '$i'].join(' · '),
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: soft,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ),
      ],
    );
  }

  Widget _writer(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.all(12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: 8,
        children: [
          Row(spacing: 6, children: [_kind(context, 'Station', false), _kind(context, 'Talkgroup', true)]),
          if (compose.group)
            TextField(
              key: const Key('text-to'),
              controller: compose.to,
              style: mono.copyWith(fontSize: 15),
              decoration: boxed(context, 'To talkgroup'),
              keyboardType: TextInputType.number,
              inputFormatters: [FilteringTextInputFormatter.digitsOnly, LengthLimitingTextInputFormatter(8)],
              onTapOutside: (_) => FocusManager.instance.primaryFocus?.unfocus(),
            )
          else ...[
            StationField(session, compose.to, fieldKey: const Key('text-to'), label: 'To ID or callsign'),
            if (compose.to.text.trim().isEmpty) _recent(context),
          ],
          TextField(
            key: const Key('text'),
            controller: compose.text,
            decoration: boxed(context, 'Message', helper: session.online ? 'Enter sends' : 'Not connected'),
            textInputAction: TextInputAction.send,
            inputFormatters: [LengthLimitingTextInputFormatter(Session.longestText)],
            onSubmitted: (_) => _send(),
            onTapOutside: (_) => FocusManager.instance.primaryFocus?.unfocus(),
          ),
          FilledButton(
            style: FilledButton.styleFrom(backgroundColor: context.colours.strong, foregroundColor: context.colours.onStrong),
            onPressed: _ready ? _send : null,
            child: const Text('Send message'),
          ),
        ],
      ),
    );
  }
}
