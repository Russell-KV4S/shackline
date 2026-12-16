import 'package:flutter/gestures.dart' show kPrimaryButton;
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'cast.dart';
import 'main.dart';
import 'messages.dart';
import 'recordings.dart';
import 'session.dart';
import 'settings.dart';
import 'stations.dart';
import 'theme.dart';
import 'updates.dart';

/// The screen used while connected.
class RadioPage extends StatefulWidget {
  const RadioPage(this.session, {super.key});

  final Session session;

  @override
  State<RadioPage> createState() => _RadioPageState();
}

class _RadioPageState extends State<RadioPage> {
  static const _menuWidth = 232.0;
  static const _messagesWidth = 320.0;
  /// Narrower than this, the side menu covers the screen instead of sharing it.
  static const _menuDocks = 820.0;
  /// The least the middle of the screen is squeezed to.
  static const _middle = 460.0;

  final _number = TextEditingController();
  final _compose = Compose();
  bool _showLog = false;

  /// The menu, opened over a narrow window.
  bool _menuOver = false;

  /// Why the dashboard could not be opened.
  String? _dashboardProblem;
  bool _wasIncoming = false;

  Session get session => widget.session;

  @override
  void initState() {
    super.initState();
    _wasIncoming = session.call.phase == Phase.incoming;
    session.addListener(_watchIncoming);
    HardwareKeyboard.instance.addHandler(_hardwareKey);
  }

  @override
  void didUpdateWidget(RadioPage oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      oldWidget.session.removeListener(_watchIncoming);
      _wasIncoming = widget.session.call.phase == Phase.incoming;
      widget.session.addListener(_watchIncoming);
    }
  }

  void _watchIncoming() {
    final incoming = session.call.phase == Phase.incoming;
    if (incoming && !_wasIncoming && mounted) {
      Navigator.of(context).popUntil((r) => r.isFirst);
    }
    _wasIncoming = incoming;
  }

  @override
  void dispose() {
    session.removeListener(_watchIncoming);
    HardwareKeyboard.instance.removeHandler(_hardwareKey);
    session.release();
    _number.dispose();
    _compose.dispose();
    super.dispose();
  }

  bool get _canTalk =>
      session.online &&
      switch (session.call.phase) {
        Phase.idle => session.talkGroup != null,
        Phase.connected => !session.call.theirs,
        _ => false,
      };

  /// The space bar is a talk button, except while typing.
  bool _hardwareKey(KeyEvent event) {
    if (event.logicalKey != LogicalKeyboardKey.space) return false;
    if (event is KeyUpEvent) {
      if (session.held) {
        session.talkUp();
        return true;
      }
      return false;
    }
    final route = ModalRoute.of(context);
    if (route == null || !route.isCurrent) return false;
    final typing = FocusManager.instance.primaryFocus?.context?.findAncestorStateOfType<EditableTextState>() != null;
    if (typing) return false;
    if (event is KeyRepeatEvent) return _canTalk;
    if (event is KeyDownEvent && _canTalk) {
      if (session.call.phase == Phase.connected && session.call.duplex) {
        session.toggleMute();
      } else {
        session.talkDown();
      }
      return true;
    }
    return false;
  }

  void _dial(bool duplex) {
    final peer = session.resolve(_number.text);
    if (peer == null) return;
    // Take the focus from the number, so that the space bar talks again.
    FocusManager.instance.primaryFocus?.unfocus();
    setState(() => _menuOver = false);
    session.dial(peer, duplex: duplex);
  }

  Future<void> _addGroup() async {
    session.release();
    final text = await showDialog<String>(context: context, builder: (_) => _AddGroup(session));
    if (!mounted || !_changeable) return;
    final added = parseGroups(text ?? '');
    if (added == null || added.isEmpty) return;
    if (added.every(session.groups.contains)) {
      session.selectGroup(added.first);
      return;
    }
    session.setGroups([...session.groups, ...added], talk: added.first);
  }

  /// Leaving restarts the connection, so a stray click should not do it.
  Future<void> _leave(int group) async {
    session.release();
    final sure = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text('Leave talkgroup $group?'),
        content: const Text('The connection restarts without it.'),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: const Text('Stay')),
          FilledButton(onPressed: () => Navigator.pop(context, true), child: const Text('Leave')),
        ],
      ),
    );
    if (sure == true && mounted && _changeable) session.setGroups([...session.groups]..remove(group));
  }

  bool get _docks => MediaQuery.sizeOf(context).width >= _menuDocks;
  bool get _menuShown => _docks ? session.menuOpen : _menuOver;

  /// Whether the message panel has room beside the rest.
  bool get _messagesDock => MediaQuery.sizeOf(context).width - (_docks && session.menuOpen ? _menuWidth : 0) - _messagesWidth >= _middle;

  void _showMenu(bool show) {
    if (_docks) {
      session.setMenuOpen(show);
    } else {
      if (show) session.release();
      if (show && session.messagesOpen) session.setMessagesOpen(false);
      setState(() => _menuOver = show);
    }
  }

  void _showMessages(bool show) {
    if (show && !_messagesDock) session.release();
    if (show) setState(() => _menuOver = false);
    session.setMessagesOpen(show);
  }

  /// Puts a station from the list in the number box, bringing the box into view.
  /// It does not call.
  void _pick(int station) {
    _number.text = '$station';
    if (session.messagesOpen) _compose.address(station, group: false);
    if (!_menuShown) _showMenu(true);
  }

  void _writeTo(int station) {
    _compose.address(station, group: false);
    _showMessages(true);
  }

  Future<void> _openDashboard() async {
    session.release();
    String? problem;
    try {
      await session.browse(Session.dashboardPage);
    } catch (e) {
      problem = 'Could not open your browser: $e';
    }
    if (mounted) setState(() => _dashboardProblem = problem);
  }

  @override
  Widget build(BuildContext context) {
    final menuDocked = _docks && session.menuOpen;
    final menuOver = !_docks && _menuOver;
    final messagesDocked = session.messagesOpen && _messagesDock;
    final messagesOver = session.messagesOpen && !_messagesDock;
    final width = MediaQuery.sizeOf(context).width;
    return Scaffold(
      appBar: TopBar(
          id: session.id,
          callsign: session.shownCallsign,
          leading: IconButton(
            icon: const Icon(Icons.menu),
            color: context.colours.onBar,
            tooltip: _menuShown ? 'Hide menu' : 'Show menu',
            onPressed: () => _showMenu(!_menuShown),
          ),
          trailing: [
            Semantics(
              label: session.online ? 'Online' : 'Connecting',
              child: Icon(Icons.circle, size: 9, color: session.online ? Brand.green : Brand.orange),
            ),
            if (width >= 520) ...[
              const SizedBox(width: 8),
              ExcludeSemantics(child: Text(session.online ? 'Online' : 'Connecting', style: TextStyle(color: context.colours.onBar))),
            ],
            const SizedBox(width: 12),
            CastToggle(session),
            RecordingsButton(session),
            IconButton(
              icon: Badge(
                isLabelVisible: session.unread > 0,
                label: Text('${session.unread}'),
                backgroundColor: Brand.orange,
                textColor: Brand.ink,
                child: Icon(session.messagesOpen ? Icons.chat_bubble : Icons.chat_bubble_outline, size: 20),
              ),
              color: context.colours.onBar,
              tooltip: session.messagesOpen ? 'Hide messages' : 'Show messages',
              onPressed: () => _showMessages(!session.messagesOpen),
            ),
          ],
        ),
        body: SafeArea(
          top: false,
          child: Stack(
            children: [
              Positioned.fill(
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    if (menuDocked) SizedBox(width: _menuWidth, child: _menu()),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          if (session.updates.newer != null) Padding(padding: const EdgeInsets.fromLTRB(12, 10, 12, 0), child: UpdateNotice(session)),
                          _Banner(session),
                          Expanded(child: _record()),
                          _talkBar(width >= _menuDocks ? 24 : 12),
                        ],
                      ),
                    ),
                    if (messagesDocked) SizedBox(width: _messagesWidth, child: _messagePanel()),
                  ],
                ),
              ),
              if (menuOver || messagesOver)
                Positioned.fill(
                  child: GestureDetector(
                    onTap: () => menuOver ? _showMenu(false) : _showMessages(false),
                    child: const ColoredBox(color: Color(0x66000000)),
                  ),
                ),
              if (menuOver) Positioned(left: 0, top: 0, bottom: 0, width: _menuWidth, child: _menu()),
              if (messagesOver) Positioned(right: 0, top: 0, bottom: 0, width: width < _messagesWidth ? width : _messagesWidth, child: _messagePanel()),
            ],
          ),
        ),
    );
  }

  Widget _messagePanel() => MessagePanel(session, _compose, onClose: () => _showMessages(false));

  /// Logging in again would end a call or cut a transmission short.
  bool get _changeable => session.call.phase == Phase.idle && !session.transmitting;

  bool get _free => session.online && session.call.phase == Phase.idle;

  /// Talkgroups and the dialler, with the settings at the bottom.
  Widget _menu() {
    return Material(
      color: context.colours.side,
      child: DecoratedBox(
        position: DecorationPosition.foreground,
        decoration: BoxDecoration(border: Border(right: BorderSide(color: context.colours.rule))),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Expanded(
              child: CustomScrollView(
                slivers: [
                  SliverFillRemaining(
                    hasScrollBody: false,
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        _groupsHeading(),
                        if (!session.scan && session.groups.length > 1)
                          Padding(padding: const EdgeInsets.fromLTRB(16, 0, 16, 8), child: Text('Only the Transmit group is heard.', style: TextStyle(color: context.colours.soft, fontSize: 13))),
                        if (session.groups.isEmpty)
                          Padding(padding: EdgeInsets.fromLTRB(16, 0, 16, 4), child: Text('None joined. Add one to talk to a group.', style: TextStyle(color: context.colours.soft, fontSize: 13))),
                        for (final g in session.groups) _groupRow(g),
                        Align(
                          alignment: Alignment.centerLeft,
                          child: Padding(
                            padding: const EdgeInsets.all(4),
                            child: TextButton(onPressed: _changeable ? _addGroup : null, child: const Text('Add talkgroup')),
                          ),
                        ),
                        const Spacer(),
                        Divider(height: 1, color: context.colours.rule),
                        Padding(
                          padding: const EdgeInsets.all(16),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            spacing: 8,
                            children: [
                              const Text('Call a station', style: TextStyle(fontWeight: FontWeight.w700)),
                              _numberField(),
                              _callButton(),
                              _duplexButton('Full duplex call'),
                            ],
                          ),
                        ),
                      ],
                    ),
                  ),
                ],
              ),
            ),
            Divider(height: 1, color: context.colours.edge),
            Tooltip(
              message: 'Opens ${Session.dashboardPage} in your browser',
              child: _footer(
                Icons.open_in_new,
                'TetraX dashboard',
                () {
                  setState(() => _menuOver = false);
                  _openDashboard();
                },
                key: const Key('dashboard'),
              ),
            ),
            if (_dashboardProblem != null)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
                child: Text(_dashboardProblem!, style: TextStyle(color: context.colours.red, fontSize: 12)),
              ),
            _footer(Icons.settings_outlined, 'Settings', () {
              setState(() => _menuOver = false);
              openSettings(context, session);
            }),
            _footer(Icons.logout, 'Disconnect', session.disconnect),
          ],
        ),
      ),
    );
  }

  Widget _footer(IconData icon, String label, VoidCallback act, {Key? key}) => InkWell(
        key: key,
        onTap: act,
        child: SizedBox(
          height: 46,
          child: Row(
            spacing: 12,
            children: [
              const SizedBox(width: 4),
              Icon(icon, size: 19, color: context.colours.soft),
              Expanded(child: Text(label, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: FontWeight.w600))),
            ],
          ),
        ),
      );

  Widget _groupsHeading() => Padding(
        padding: const EdgeInsets.fromLTRB(16, 6, 8, 2),
        child: Row(
          children: [
            const Expanded(child: Text('Talkgroups', style: TextStyle(fontWeight: FontWeight.w700))),
            MergeSemantics(
              child: Tooltip(
                message: session.scan ? 'Hearing every talkgroup joined' : 'Hearing only the Transmit group',
                child: Row(
                  children: [
                    const Text('Scan', style: TextStyle(fontSize: 13)),
                    const SizedBox(width: 4),
                    Switch(key: const Key('scan'), value: session.scan, onChanged: session.setScan),
                  ],
                ),
              ),
            ),
          ],
        ),
      );

  Widget _groupRow(int g) {
    final chosen = g == session.talkGroup;
    final name = session.groupName(g) ?? (g == 9990 ? 'Parrot' : null);
    final colour = chosen ? context.colours.page : context.colours.text;
    return Material(
      color: chosen ? context.colours.accent : Colors.transparent,
      shape: Border(bottom: BorderSide(color: context.colours.rule)),
      child: InkWell(
        onTap: () {
          session.selectGroup(g);
          setState(() => _menuOver = false);
        },
        child: Semantics(
          selected: chosen,
          child: SizedBox(
            height: 48,
            child: Row(
              children: [
                const SizedBox(width: 16),
                Text('$g', style: mono.copyWith(fontSize: 16, color: colour, fontWeight: chosen ? FontWeight.w700 : FontWeight.w400)),
                const SizedBox(width: 10),
                Expanded(
                  child: Column(
                    mainAxisAlignment: MainAxisAlignment.center,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      if (name != null)
                        Text(name, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: chosen ? context.colours.page : context.colours.soft, fontSize: 13, height: 1.2)),
                      if (chosen)
                        Text('Transmit', style: TextStyle(color: context.colours.page, fontSize: 12, height: 1.2, fontWeight: FontWeight.w600)),
                    ],
                  ),
                ),
                IconButton(
                  icon: const Icon(Icons.close, size: 16),
                  color: chosen ? context.colours.page : context.colours.soft,
                  tooltip: 'Leave talkgroup $g',
                  onPressed: _changeable ? () => _leave(g) : null,
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _numberField() => StationField(
        session,
        _number,
        fieldKey: const Key('number'),
        label: 'ID or callsign',
        onSubmitted: () {
          if (_free) _dial(false);
        },
      );

  Widget _callButton() => FilledButton(
        style: FilledButton.styleFrom(backgroundColor: context.colours.strong, foregroundColor: context.colours.onStrong),
        onPressed: _free ? () => _dial(false) : null,
        child: const Text('Call'),
      );

  Widget _duplexButton(String label) => OutlinedButton(
        style: OutlinedButton.styleFrom(backgroundColor: context.colours.page),
        onPressed: _free ? () => _dial(true) : null,
        child: Text(label),
      );

  /// Who has been heard, or what the engine has said.
  Widget _record() {
    Widget tab(String label, bool log) {
      final on = _showLog == log;
      return DecoratedBox(
        decoration: BoxDecoration(border: Border(bottom: BorderSide(color: on ? context.colours.text : Colors.transparent, width: 2))),
        child: TextButton(
          style: TextButton.styleFrom(foregroundColor: on ? context.colours.text : context.colours.soft),
          onPressed: () => setState(() => _showLog = log),
          child: Text(label),
        ),
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(24, 8, 16, 0),
          child: Row(
            children: [
              Expanded(child: Text(_showLog ? 'Log' : 'Last heard', style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w700))),
              tab('Stations', false),
              tab('Log', true),
            ],
          ),
        ),
        Expanded(child: _showLog ? _Log(session.log) : _History(session, onPick: _pick, onWrite: _writeTo)),
      ],
    );
  }

  Widget _talkBar(double side) => Container(
        decoration: BoxDecoration(border: Border(top: BorderSide(color: context.colours.rule))),
        padding: EdgeInsets.fromLTRB(side, 12, side, 16),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          spacing: 8,
          children: [
            _VolumeSlider(session, mic: false),
            _VolumeSlider(session, mic: true),
            _SignalPanel(session),
            Row(
              spacing: 8,
              children: [
                Expanded(child: _TalkButton(session)),
                _SoundButton(session),
              ],
            ),
          ],
        ),
      );
}

/// What is happening now: who is speaking, or the state of an individual call.
class _Banner extends StatelessWidget {
  const _Banner(this.session);

  final Session session;

  @override
  Widget build(BuildContext context) {
    final call = session.call;
    final heard = session.heard;
    final onAir = session.transmitting && !(call.duplex && session.muted);
    if (call.phase != Phase.idle) return _inCall(context, call, onAir);
    if (!session.online) return _frame(context, context.colours.amber, context.colours.amberWash, 'Offline', 'Not connected yet', 'The log gives the reason', '');
    if (session.transmitting) {
      return _frame(context, context.colours.red, context.colours.redWash, 'Transmitting', 'TG ${session.talkGroup}', 'You are on the air', 'Group call');
    }
    if (heard != null) {
      final label = session.label(heard.source);
      return _frame(
        context,
        context.colours.accent,
        context.colours.accentWash,
        'Receiving',
        label,
        heard.private ? 'Individual call' : 'Talkgroup ${heard.group}',
        heard.private ? 'To you' : 'Group call',
        who: identity(session.who(heard.source), place: true),
        useMono: label != '${heard.source}',
      );
    }
    return _frame(context, context.colours.soft, context.colours.side, 'Quiet', 'Listening', session.talkGroup == null ? 'No talkgroup' : 'Talkgroup ${session.talkGroup}', session.scan ? 'Selected to transmit' : 'Scan off');
  }

  Widget _tag(BuildContext context, Color colour, String text) => Container(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
        decoration: BoxDecoration(color: colour, borderRadius: BorderRadius.circular(3)),
        child: Text(text, style: TextStyle(color: context.colours.page, fontWeight: FontWeight.w700)),
      );

  Widget _box(Color colour, Color wash, Widget child) => Container(
        constraints: const BoxConstraints(minHeight: 128),
        padding: const EdgeInsets.symmetric(horizontal: 24, vertical: 14),
        decoration: BoxDecoration(color: wash, border: Border(bottom: BorderSide(color: colour, width: 3))),
        alignment: Alignment.centerLeft,
        child: child,
      );

  /// [big] is set large in the station face unless it is a word. [who] says who a
  /// callsign shown there belongs to.
  Widget _frame(BuildContext context, Color colour, Color wash, String state, String big, String right, String under, {String? who, bool useMono = false}) {
    final number = who != null || useMono || int.tryParse(big) != null || big.startsWith('TG ');
    final headline = FittedBox(
      fit: BoxFit.scaleDown,
      alignment: Alignment.centerLeft,
      child: Text(big, style: number ? mono.copyWith(fontSize: 52, fontWeight: FontWeight.w700) : const TextStyle(fontSize: 28, fontWeight: FontWeight.w600)),
    );
    final main = who == null
        ? headline
        : Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [headline, Text(who, maxLines: 2, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 15))],
          );
    Widget detail(CrossAxisAlignment side) => Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: side,
          children: [
            Text(right, style: const TextStyle(fontSize: 18, fontWeight: FontWeight.w600)),
            Text(under, style: TextStyle(color: context.colours.soft)),
          ],
        );
    return _box(
      colour,
      wash,
      LayoutBuilder(
        // Where there is no room beside the number, the detail goes under it.
        builder: (context, size) => size.maxWidth < 520
            ? Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                spacing: 4,
                children: [_tag(context, colour, state), main, detail(CrossAxisAlignment.start)],
              )
            : Row(
                children: [
                  _tag(context, colour, state),
                  const SizedBox(width: 24),
                  Expanded(child: main),
                  const SizedBox(width: 16),
                  detail(CrossAxisAlignment.end),
                ],
              ),
      ),
    );
  }

  Widget _inCall(BuildContext context, CallState call, bool onAir) {
    final incoming = call.phase == Phase.incoming;
    final live = onAir && call.phase == Phase.connected;
    final colour = incoming ? context.colours.amber : (live ? context.colours.red : context.colours.accent);
    final wash = incoming ? context.colours.amberWash : (live ? context.colours.redWash : context.colours.accentWash);
    final peer = session.label(call.peer);
    final person = session.who(call.peer);
    final title = switch (call.phase) {
      Phase.calling => 'Calling $peer',
      Phase.ringing => '$peer is ringing',
      Phase.incoming => 'Incoming call from $peer',
      Phase.answering => 'Answering $peer',
      _ => 'In a call with $peer',
    };
    final note = switch (call.phase) {
      Phase.incoming when call.duplex => 'Full duplex: answering opens your microphone for the whole call. Use a headset.',
      Phase.connected when call.duplex => session.muted ? 'Your microphone is muted.' : 'YOUR MICROPHONE IS LIVE. Use a headset.',
      Phase.connected when session.transmitting => 'You have the turn.',
      Phase.connected when call.theirs => 'They have the turn.',
      Phase.connected => '${session.latch ? 'Press the talk button to speak, and again to finish.' : 'Hold the talk button to speak.'} The call can end after about 5 seconds with nobody talking.',
      _ => '',
    };
    return _box(
      colour,
      wash,
      Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: 8,
        children: [
          Row(
            spacing: 12,
            children: [
              _tag(context, colour, call.duplex ? 'Full duplex' : 'Half duplex'),
              Expanded(child: Text(title, style: const TextStyle(fontSize: 24, fontWeight: FontWeight.w700))),
            ],
          ),
          if (person != null) Text(identity(person, place: true)!, style: const TextStyle(fontWeight: FontWeight.w600)),
          if (note.isNotEmpty) Text(note),
          Row(
            spacing: 8,
            children: [
              if (incoming) FilledButton(onPressed: session.answer, child: const Text('Answer')),
              FilledButton(
                style: FilledButton.styleFrom(backgroundColor: context.colours.red, foregroundColor: context.colours.page),
                onPressed: session.hangUp,
                child: Text(incoming ? 'Reject' : 'Hang up'),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

String _clockTime(DateTime t) => '${'${t.hour}'.padLeft(2, '0')}:${'${t.minute}'.padLeft(2, '0')}';

String _length(Over o) {
  final end = o.end;
  if (end == null) return 'now';
  final seconds = end.difference(o.start).inSeconds.clamp(0, 1 << 30);
  return '${seconds ~/ 60}:${'${seconds % 60}'.padLeft(2, '0')}';
}

/// The overs heard and sent, newest first.
class _History extends StatelessWidget {
  const _History(this.session, {required this.onPick, required this.onWrite});

  final Session session;
  final void Function(int station) onPick;
  final void Function(int station) onWrite;

  static Widget _cells(Widget time, Widget station, Widget to, Widget length, [Widget? write]) => Row(
        children: [
          SizedBox(width: 64, child: time),
          Expanded(flex: 7, child: station),
          Expanded(flex: 4, child: to),
          SizedBox(width: 56, child: Align(alignment: Alignment.centerRight, child: length)),
          SizedBox(width: 44, height: 32, child: write),
        ],
      );

  static Widget _text(String text, TextStyle style) => Text(text, maxLines: 1, overflow: TextOverflow.ellipsis, style: style);

  @override
  Widget build(BuildContext context) {
    final overs = session.history;
    if (overs.isEmpty) {
      return Padding(padding: EdgeInsets.fromLTRB(24, 16, 24, 0), child: Text('Nobody heard yet.', style: TextStyle(color: context.colours.soft)));
    }
    final heading = TextStyle(color: context.colours.soft, fontWeight: FontWeight.w600);
    final plain = mono.copyWith(fontSize: 14);
    return Column(
      children: [
        Container(
          margin: const EdgeInsets.symmetric(horizontal: 24),
          padding: const EdgeInsets.symmetric(vertical: 6),
          decoration: BoxDecoration(border: Border(bottom: BorderSide(color: context.colours.edge))),
          child: _cells(_text('Time', heading), _text('Station', heading), _text('To', heading), _text('Length', heading)),
        ),
        Expanded(
          child: ListView.builder(
            itemCount: overs.length,
            itemBuilder: (context, i) {
              final o = overs[i];
              // The other station in this over, if there is one to call.
              final other = !o.mine ? o.source : (o.private ? o.group : null);
              final to = !o.private ? 'TG ${o.group}' : (o.mine ? session.label(o.group) : 'You');
              final person = session.who(o.source);
              final name = o.mine ? '${session.shownCallsign.isEmpty ? o.source : session.shownCallsign} (you)' : session.label(o.source);
              return Material(
                color: o.end == null ? context.colours.accentWash : Colors.transparent,
                child: InkWell(
                  onTap: other == null ? null : () => onPick(other),
                  child: Container(
                    margin: const EdgeInsets.symmetric(horizontal: 24),
                    padding: const EdgeInsets.symmetric(vertical: 5),
                    decoration: BoxDecoration(border: Border(bottom: BorderSide(color: context.colours.rule))),
                    child: _cells(
                      _text(_clockTime(o.start), plain),
                      Column(
                        mainAxisSize: MainAxisSize.min,
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          _text(name, o.mine ? plain.copyWith(color: context.colours.soft) : plain.copyWith(fontWeight: FontWeight.w700)),
                          // Under a callsign, the number it stands for and whose it is.
                          if (!o.mine && person != null)
                            _text(identity(person)!, TextStyle(fontSize: 12, color: context.colours.soft)),
                        ],
                      ),
                      _text(to, plain),
                      _text(_length(o), plain),
                      other == null
                          ? null
                          : IconButton(
                              padding: EdgeInsets.zero,
                              icon: const Icon(Icons.chat_bubble_outline, size: 16),
                              color: context.colours.soft,
                              tooltip: 'Message ${session.label(other)}',
                              onPressed: () => onWrite(other),
                            ),
                    ),
                  ),
                ),
              );
            },
          ),
        ),
      ],
    );
  }
}

/// Held to talk, or latched if the user prefers; in full duplex, pressed to mute and unmute.
/// Dark when ready: red means the microphone is on the air.
class _TalkButton extends StatelessWidget {
  const _TalkButton(this.session);

  final Session session;

  @override
  Widget build(BuildContext context) {
    final call = session.call;
    final duplex = call.phase == Phase.connected && call.duplex;
    final enabled = session.online &&
        switch (call.phase) {
          Phase.idle => session.talkGroup != null,
          Phase.connected => !call.theirs,
          _ => false,
        };
    final live = session.transmitting && !(duplex && session.muted);
    // The time-out does not run in full duplex.
    final left = live && !duplex ? session.left : null;
    final label = !enabled
        ? (call.phase == Phase.connected ? 'They are talking' : 'Cannot talk now')
        : duplex
            ? (session.muted ? 'Muted: press to unmute' : 'Live: press to mute')
            : live
                ? (session.latch ? 'TRANSMITTING: press to stop' : 'TRANSMITTING')
                : '${session.latch ? 'Press' : 'Hold'} to talk ${call.phase == Phase.connected ? 'to ${session.label(call.peer)}' : 'on TG ${session.talkGroup}'}';
    final background = live ? context.colours.red : (enabled ? context.colours.strong : context.colours.rule);
    final foreground = live ? context.colours.page : (enabled ? context.colours.onStrong : context.colours.soft);
    return Semantics(
      button: true,
      label: left == null ? label : '$label, $left seconds left',
      child: Listener(
        key: const Key('talk'),
        onPointerDown: (e) {
          if (!enabled || e.buttons != kPrimaryButton) return;
          duplex ? session.toggleMute() : session.talkDown();
        },
        // Let go even if the button has changed meanwhile.
        onPointerUp: (_) => session.talkUp(),
        onPointerCancel: (_) => session.talkUp(),
        child: MouseRegion(
          cursor: enabled ? SystemMouseCursors.click : MouseCursor.defer,
          child: Container(
            height: 76,
            alignment: Alignment.center,
            padding: const EdgeInsets.symmetric(horizontal: 12),
            decoration: BoxDecoration(color: background, borderRadius: BorderRadius.circular(4)),
            child: ExcludeSemantics(
              child: FittedBox(
                fit: BoxFit.scaleDown,
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  spacing: 14,
                  children: [
                    Icon(live ? Icons.mic : (duplex ? Icons.mic_off : Icons.mic_none), color: foreground),
                    Text(label, style: TextStyle(color: foreground, fontSize: 22, fontWeight: FontWeight.w700)),
                    if (left != null)
                      _Countdown(left, background: background, foreground: foreground)
                    else if (enabled && !duplex)
                      Container(
                        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 1),
                        decoration: BoxDecoration(border: Border.all(color: foreground), borderRadius: BorderRadius.circular(3)),
                        child: Text('Space', style: TextStyle(color: foreground, fontSize: 13)),
                      ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// What is left of the time-out. Filled in for the last ten seconds.
class _Countdown extends StatelessWidget {
  const _Countdown(this.seconds, {required this.background, required this.foreground});

  final int seconds;
  final Color background;
  final Color foreground;

  /// Seconds left at which it is made to stand out.
  static const _soon = 10;

  @override
  Widget build(BuildContext context) {
    final soon = seconds <= _soon;
    return Container(
      key: const Key('countdown'),
      constraints: const BoxConstraints(minWidth: 72),
      alignment: Alignment.center,
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 2),
      decoration: BoxDecoration(
        color: soon ? foreground : null,
        border: Border.all(color: foreground, width: 2),
        borderRadius: BorderRadius.circular(3),
      ),
      child: Text(
        '${seconds ~/ 60}:${'${seconds % 60}'.padLeft(2, '0')}',
        style: mono.copyWith(color: soon ? background : foreground, fontSize: 24, fontWeight: FontWeight.w700),
      ),
    );
  }
}

/// How loud received audio is, or the microphone. Past 100% is a gain, for a quiet signal.
class _VolumeSlider extends StatelessWidget {
  const _VolumeSlider(this.session, {required this.mic});

  final Session session;
  final bool mic;

  @override
  Widget build(BuildContext context) {
    final percent = mic ? session.micVolume : session.volume;
    final most = mic ? 300.0 : 200.0;
    return Tooltip(
      message: mic
          ? 'How loud your microphone is. Past 100% it is boosted. This changes what is sent.'
          : 'How loud received audio is. Past 100% it is boosted, for a quiet signal.',
      child: Row(
        children: [
          SizedBox(width: 28, child: Text(mic ? 'TX' : 'RX', style: TextStyle(color: context.colours.soft, fontWeight: FontWeight.w700))),
          Icon(mic ? (percent == 0 ? Icons.mic_off : Icons.mic) : (percent == 0 ? Icons.volume_mute : Icons.volume_down), size: 20, color: context.colours.soft),
          Expanded(
            child: Slider(
              key: Key(mic ? 'mic-volume' : 'volume'),
              value: percent.toDouble(),
              max: most,
              divisions: most ~/ 5,
              label: '$percent%',
              semanticFormatterCallback: (v) => '${mic ? 'Microphone' : 'Received audio'} ${v.round()} percent',
              onChanged: (v) => mic ? session.setMicVolume(v.round()) : session.setVolume(v.round()),
            ),
          ),
          SizedBox(
            width: 52,
            child: Text('$percent%', textAlign: TextAlign.end, style: TextStyle(color: percent > 100 ? context.colours.amber : context.colours.soft, fontWeight: FontWeight.w700)),
          ),
        ],
      ),
    );
  }
}

/// A light for transmitting and one for receiving, each with how loud it is. TetraX
/// gives no radio signal strength, so the bars show audio level: what the
/// microphone sends, and received audio before the RX volume (so it still moves
/// with the sound off).
class _SignalPanel extends StatelessWidget {
  const _SignalPanel(this.session);

  final Session session;

  @override
  Widget build(BuildContext context) {
    final call = session.call;
    final duplex = call.phase == Phase.connected && call.duplex;
    // Lit exactly when the talk button is red.
    final tx = session.transmitting && !(duplex && session.muted);
    final rx = session.heard != null;
    return Row(
      spacing: 16,
      children: [
        Expanded(
          child: _Signal(
            name: 'TX',
            on: tx,
            level: tx ? session.txLevel : 0,
            colour: context.colours.red,
            tip: 'Lit while you are on the air. The bar is how loud your microphone is going out; amber means close to the top.',
          ),
        ),
        Expanded(
          child: _Signal(
            name: 'RX',
            on: rx,
            level: rx ? session.rxLevel : 0,
            colour: context.colours.accent,
            tip: 'Lit while a station is heard. The bar is how loud it arrives, before the RX volume; amber means close to the top.',
          ),
        ),
      ],
    );
  }
}

class _Signal extends StatelessWidget {
  const _Signal({required this.name, required this.on, required this.level, required this.colour, required this.tip});

  final String name;
  final bool on;

  /// 0 to 100, on a dB scale.
  final int level;
  final Color colour;
  final String tip;

  /// From here up the audio is close to full scale, and may be clipped.
  static const _loud = 90;

  @override
  Widget build(BuildContext context) {
    final key = name.toLowerCase();
    return Tooltip(
      message: tip,
      child: Semantics(
        label: on ? '$name on, level $level percent' : '$name off',
        child: ExcludeSemantics(
          child: Row(
            children: [
              SizedBox(width: 28, child: Text(name, style: TextStyle(color: on ? colour : context.colours.soft, fontWeight: FontWeight.w700))),
              Container(
                key: Key('$key-${on ? 'on' : 'off'}'),
                width: 14,
                height: 14,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  color: on ? colour : context.colours.side,
                  border: Border.all(color: on ? colour : context.colours.edge),
                ),
              ),
              const SizedBox(width: 10),
              Expanded(
                child: Container(
                  height: 10,
                  alignment: Alignment.centerLeft,
                  clipBehavior: Clip.antiAlias,
                  decoration: BoxDecoration(
                    color: context.colours.side,
                    border: Border.all(color: context.colours.edge),
                    borderRadius: BorderRadius.circular(3),
                  ),
                  child: FractionallySizedBox(
                    key: Key('$key-level'),
                    widthFactor: level.clamp(0, 100) / 100,
                    heightFactor: 1,
                    child: ColoredBox(color: level >= _loud ? context.colours.amber : colour),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Mutes and unmutes received audio. Amber while muted, so that silence is not
/// mistaken for a quiet channel.
class _SoundButton extends StatelessWidget {
  const _SoundButton(this.session);

  final Session session;

  @override
  Widget build(BuildContext context) {
    final off = session.silenced;
    return Tooltip(
      message: off ? 'Unmute received audio' : 'Mute received audio',
      child: OutlinedButton(
        key: const Key('sound'),
        style: OutlinedButton.styleFrom(
          fixedSize: const Size(96, 76),
          padding: EdgeInsets.zero,
          foregroundColor: context.colours.text,
          backgroundColor: off ? context.colours.amberWash : context.colours.page,
          side: BorderSide(color: off ? context.colours.amber : context.colours.edge, width: off ? 2 : 1),
          shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(4)),
        ),
        onPressed: session.toggleSound,
        child: Column(
          mainAxisAlignment: MainAxisAlignment.center,
          spacing: 4,
          children: [
            Icon(off ? Icons.volume_off : Icons.volume_up),
            Text(off ? 'Sound off' : 'Sound on', style: const TextStyle(fontSize: 13, fontWeight: FontWeight.w700)),
          ],
        ),
      ),
    );
  }
}

/// What the engine has reported, newest at the bottom.
class _Log extends StatelessWidget {
  const _Log(this.lines);

  final List<String> lines;

  @override
  Widget build(BuildContext context) {
    return SelectionArea(
      child: ListView.builder(
        reverse: true,
        padding: const EdgeInsets.symmetric(horizontal: 24, vertical: 8),
        itemCount: lines.length,
        itemBuilder: (context, i) => Text(lines[lines.length - 1 - i], style: mono.copyWith(fontSize: 13)),
      ),
    );
  }
}

class _AddGroup extends StatefulWidget {
  const _AddGroup(this.session);

  final Session session;

  @override
  State<_AddGroup> createState() => _AddGroupState();
}

class _AddGroupState extends State<_AddGroup> {
  final _text = TextEditingController();
  String? _problem;

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  void _done() {
    final id = widget.session.resolveGroup(_text.text);
    if (id == null) {
      final named = _text.text.trim().isNotEmpty && !RegExp(r'^[0-9]+$').hasMatch(_text.text.trim());
      setState(() => _problem = named ? 'Choose one of the talkgroups listed, or type its number' : 'Enter a talkgroup number between 1 and 16777215');
      return;
    }
    Navigator.pop(context, '$id');
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Join a talkgroup'),
      content: SizedBox(
        width: 380,
        child: GroupField(
          widget.session,
          _text,
          fieldKey: const Key('join-group'),
          label: 'Talkgroup number or name',
          helper: 'The connection restarts to join it',
          error: _problem,
          autofocus: true,
          onChanged: () {
            if (_problem != null) setState(() => _problem = null);
          },
          onSubmitted: _done,
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: const Text('Cancel')),
        FilledButton(onPressed: _done, child: const Text('Join')),
      ],
    );
  }
}
