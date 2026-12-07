/// The recordings screen: listening again to what was heard and sent.
library;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'session.dart';
import 'stations.dart';
import 'theme.dart';

Future<void> openRecordings(BuildContext context, Session session) async {
  // Nothing stays on the air behind another screen.
  session.release();
  session.refreshRecordings();
  await Navigator.push<void>(context, MaterialPageRoute(builder: (_) => RecordingsPage(session)));
  session.stopReplay();
}

/// The button on the top bar, with a dot while something received has not been replayed.
class RecordingsButton extends StatelessWidget {
  const RecordingsButton(this.session, {super.key});

  final Session session;

  @override
  Widget build(BuildContext context) => IconButton(
        icon: Badge(isLabelVisible: session.hasUnheard, smallSize: 8, backgroundColor: Brand.green, child: const Icon(Icons.replay, size: 21)),
        color: context.colours.onBar,
        tooltip: 'Recordings',
        onPressed: () => openRecordings(context, session),
      );
}

/// Minutes and seconds.
String span(double seconds) {
  final total = seconds < 0 ? 0 : seconds.round();
  return '${total ~/ 60}:${'${total % 60}'.padLeft(2, '0')}';
}

String sizeText(int bytes) => bytes < 1024 * 1024 ? '${(bytes / 1024).round()} KB' : '${(bytes / (1024 * 1024)).toStringAsFixed(1)} MB';

const _months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

/// When, and how long ago.
String when(DateTime time, DateTime now) {
  final clock = '${'${time.hour}'.padLeft(2, '0')}:${'${time.minute}'.padLeft(2, '0')}';
  final today = time.year == now.year && time.month == now.month && time.day == now.day;
  final age = now.difference(time);
  final ago = age.inSeconds < 60
      ? 'just now'
      : age.inMinutes < 60
          ? '${age.inMinutes} min ago'
          : age.inHours < 24
              ? '${age.inHours} h ago'
              : '${age.inDays} d ago';
  return '${today ? clock : '${time.day} ${_months[time.month - 1]} $clock'} · $ago';
}

/// What a recording is of.
String recordingTitle(Session session, Recording r) {
  if (r.combined) {
    if (r.title.isNotEmpty) return r.title;
    if (r.source != 0 && r.group != 0) return r.private ? session.label(r.source) : '${session.label(r.source)} on TG ${r.group}';
    return r.group != 0 && !r.private ? 'TG ${r.group}' : 'Several stations';
  }
  if (r.sent) return 'You → ${r.private ? session.label(r.group) : 'TG ${r.group}'}';
  return r.private ? '${session.label(r.source)} (to you)' : '${session.label(r.source)} on TG ${r.group}';
}

enum _Filter { all, received, sent }

class RecordingsPage extends StatefulWidget {
  const RecordingsPage(this.session, {super.key});

  final Session session;

  @override
  State<RecordingsPage> createState() => _RecordingsPageState();
}

class _RecordingsPageState extends State<RecordingsPage> {
  final _name = TextEditingController();
  _Filter _filter = _Filter.all;
  bool _selecting = false;
  final Set<String> _selected = {};
  bool _confirming = false;
  String? _status;

  Session get session => widget.session;

  @override
  void initState() {
    super.initState();
    session.addListener(_watch);
  }

  @override
  void dispose() {
    session.removeListener(_watch);
    _name.dispose();
    super.dispose();
  }

  /// A call must not ring unseen behind this screen.
  void _watch() {
    if (session.call.phase != Phase.incoming) return;
    final route = ModalRoute.of(context);
    if (route != null && route.isCurrent) Navigator.pop(context);
  }

  List<Recording> get _shown => switch (_filter) {
        _Filter.all => session.recordings,
        _Filter.received => session.recordings.where((r) => !r.sent && !r.combined).toList(),
        _Filter.sent => session.recordings.where((r) => r.sent && !r.combined).toList(),
      };

  /// The chosen recordings that are still there.
  List<Recording> get _chosen => session.recordings.where((r) => _selected.contains(r.id)).toList();

  void _select(bool on) {
    session.stopReplay();
    setState(() {
      _selecting = on;
      _selected.clear();
      _name.clear();
      _confirming = false;
      _status = null;
    });
  }

  void _toggle(String id) => setState(() => _selected.remove(id) || _selected.add(id));

  void _play(Recording r) {
    setState(() => _status = null);
    session.replay(r.id);
  }

  void _combine() {
    final ids = [for (final r in _chosen) r.id];
    final problem = session.combineRecordings(ids, _name.text);
    _select(false);
    setState(() {
      _filter = _Filter.all;
      _status = problem ?? 'Combined ${ids.length} recordings, oldest first. The originals are kept.';
    });
  }

  void _deleteChosen() {
    final ids = [for (final r in _chosen) r.id];
    session.deleteRecordings(ids);
    _select(false);
    setState(() => _status = session.replayProblem != null ? null : (ids.length == 1 ? 'Deleted 1 recording.' : 'Deleted ${ids.length} recordings.'));
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: TopBar(
        leading: _selecting
            ? IconButton(icon: const Icon(Icons.close), color: context.colours.onBar, tooltip: 'Stop selecting', onPressed: () => _select(false))
            : IconButton(icon: const Icon(Icons.arrow_back), color: context.colours.onBar, tooltip: 'Back', onPressed: () => Navigator.pop(context)),
      ),
      body: ListenableBuilder(
        listenable: session,
        builder: (context, _) {
          final shown = _shown;
          return Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Expanded(
                child: ListView.builder(
                  padding: const EdgeInsets.symmetric(vertical: 16),
                  itemCount: shown.length + 2,
                  itemBuilder: (context, i) => _column(
                    i == 0
                        ? _head()
                        : i <= shown.length
                            ? _card(shown[i - 1])
                            : _foot(shown.isEmpty),
                  ),
                ),
              ),
              if (_selecting) _actions(),
            ],
          );
        },
      ),
    );
  }

  Widget _column(Widget child) => Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 640),
          child: Padding(padding: const EdgeInsets.symmetric(horizontal: 16), child: child),
        ),
      );

  Widget _head() {
    final chosen = _chosen;
    final shown = _shown;
    final all = shown.isNotEmpty && shown.every((r) => _selected.contains(r.id));
    final latest = session.recordings.where((r) => !r.sent && !r.combined).firstOrNull;
    final some = session.recordings.isNotEmpty;
    final status = _status ?? session.replayProblem;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: 12,
      children: [
        Row(
          children: [
            Expanded(
              child: Text(
                !_selecting
                    ? 'Recordings'
                    : chosen.isEmpty
                        ? 'Choose recordings'
                        : '${chosen.length} chosen (${span(chosen.fold(0, (t, r) => t + r.seconds))})',
                style: const TextStyle(fontSize: 24, fontWeight: FontWeight.w700),
              ),
            ),
            if (_selecting)
              TextButton(
                onPressed: () => setState(() => all ? _selected.removeAll(shown.map((r) => r.id)) : _selected.addAll(shown.map((r) => r.id))),
                child: Text(all ? 'Choose none' : 'Choose all'),
              )
            else if (some) ...[
              TextButton(onPressed: () => _select(true), child: const Text('Select')),
              TextButton(
                style: TextButton.styleFrom(foregroundColor: context.colours.soft),
                onPressed: () => setState(() => _confirming = true),
                child: const Text('Clear'),
              ),
            ],
          ],
        ),
        if (_confirming) _notice(context.colours.red, context.colours.redWash, 'Delete every recording?', [
          TextButton(onPressed: () => setState(() => _confirming = false), child: const Text('Keep them')),
          FilledButton(
            style: FilledButton.styleFrom(backgroundColor: context.colours.red, foregroundColor: context.colours.page),
            onPressed: () {
              session.clearRecordings();
              setState(() {
                _confirming = false;
                _status = session.replayProblem != null ? null : 'All recordings deleted.';
              });
            },
            child: const Text('Delete all'),
          ),
        ]),
        if (!session.saving) _notice(context.colours.amber, context.colours.amberWash, 'Saving is turned off in Settings. What was saved before can still be replayed.', const []),
        if (status != null) _notice(context.colours.edge, context.colours.side, status, const []),
        if (latest != null && !_selecting) _latest(latest),
        if (some) ...[
          Wrap(
            spacing: 6,
            runSpacing: 6,
            children: [_pill('All', _Filter.all), _pill('Received', _Filter.received), _pill('Sent', _Filter.sent)],
          ),
          Text(
            '${sizeText(session.recordings.fold(0, (t, r) => t + r.size))} · ${session.recordings.length} of ${session.recordingsMost} recordings',
            style: TextStyle(color: context.colours.soft, fontSize: 12),
          ),
        ],
        const SizedBox.shrink(),
      ],
    );
  }

  Widget _notice(Color edge, Color wash, String text, List<Widget> buttons) => Container(
        padding: const EdgeInsets.all(12),
        decoration: BoxDecoration(color: wash, border: Border.all(color: edge), borderRadius: BorderRadius.circular(4)),
        child: Wrap(
          alignment: WrapAlignment.spaceBetween,
          crossAxisAlignment: WrapCrossAlignment.center,
          spacing: 8,
          runSpacing: 8,
          children: [Text(text), if (buttons.isNotEmpty) Row(mainAxisSize: MainAxisSize.min, spacing: 8, children: buttons)],
        ),
      );

  Widget _pill(String label, _Filter filter) {
    final on = _filter == filter;
    return OutlinedButton(
      style: OutlinedButton.styleFrom(
        minimumSize: const Size(80, 36),
        backgroundColor: on ? context.colours.strong : context.colours.page,
        foregroundColor: on ? context.colours.onStrong : context.colours.text,
      ),
      onPressed: () => setState(() => _filter = filter),
      child: Semantics(selected: on, child: Text(label)),
    );
  }

  Widget _round(bool playing, Color colour, Color on, String tooltip, VoidCallback act, {double size = 44}) => IconButton(
        style: IconButton.styleFrom(backgroundColor: colour, foregroundColor: on, minimumSize: Size.square(size)),
        icon: Icon(playing ? Icons.stop : Icons.play_arrow, size: size * 0.55),
        tooltip: tooltip,
        onPressed: act,
      );

  Widget _progress(Replaying p, Color colour) => LinearProgressIndicator(value: p.of > 0 ? (p.at / p.of).clamp(0, 1) : 0, minHeight: 5, color: colour, backgroundColor: context.colours.rule);

  /// The quickest way back to what was just missed.
  Widget _latest(Recording r) {
    final playing = session.replaying?.id == r.id ? session.replaying : null;
    return Container(
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(color: context.colours.accentWash, border: Border.all(color: context.colours.accent), borderRadius: BorderRadius.circular(4)),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: 10,
        children: [
          Row(
            spacing: 14,
            children: [
              _round(playing != null, context.colours.accent, context.colours.page, playing != null ? 'Stop' : 'Replay last', () => _play(r), size: 52),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text('Last received', style: TextStyle(color: context.colours.accent, fontSize: 12, fontWeight: FontWeight.w700)),
                    Text(recordingTitle(session, r), maxLines: 1, overflow: TextOverflow.ellipsis, style: mono.copyWith(fontSize: 18, fontWeight: FontWeight.w700)),
                    Text('${when(r.time, session.clock())} · ${span(r.seconds)}', style: TextStyle(color: context.colours.soft, fontSize: 12)),
                  ],
                ),
              ),
            ],
          ),
          if (playing != null) _progress(playing, context.colours.accent),
        ],
      ),
    );
  }

  Widget _card(Recording r) {
    final playing = session.replaying?.id == r.id ? session.replaying : null;
    final accent = r.combined ? context.colours.amber : (r.sent ? context.colours.red : context.colours.accent);
    final title = recordingTitle(session, r);
    final person = r.sent || r.source == 0 ? null : identity(session.who(r.source));
    final chosen = _selected.contains(r.id);
    return Padding(
      key: ValueKey(r.id),
      padding: const EdgeInsets.only(bottom: 8),
      child: Material(
        color: chosen || playing != null ? context.colours.accentWash : context.colours.page,
        shape: Border.fromBorderSide(BorderSide(color: context.colours.rule)),
        child: InkWell(
          onTap: _selecting ? () => _toggle(r.id) : null,
          child: DecoratedBox(
            decoration: BoxDecoration(border: Border(left: BorderSide(color: accent, width: 4))),
            child: Padding(
              padding: const EdgeInsets.fromLTRB(12, 8, 6, 8),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: 8,
                children: [
                  Row(
                    spacing: 10,
                    children: [
                      if (_selecting)
                        Checkbox(value: chosen, semanticLabel: 'Choose $title', onChanged: (_) => _toggle(r.id))
                      else
                        _round(playing != null, context.colours.strong, context.colours.onStrong, playing != null ? 'Stop $title' : 'Play $title', () => _play(r)),
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Row(
                              spacing: 6,
                              children: [
                                if (r.unheard) Semantics(label: 'Not replayed', child: Icon(Icons.circle, size: 8, color: context.colours.accent)),
                                Flexible(child: Text(title, maxLines: 1, overflow: TextOverflow.ellipsis, style: mono.copyWith(fontSize: 15, fontWeight: FontWeight.w700))),
                                Text(r.combined ? 'COMBINED' : (r.sent ? 'TX' : 'RX'), style: TextStyle(color: accent, fontSize: 11, fontWeight: FontWeight.w700)),
                              ],
                            ),
                            if (person != null) Text(person, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: context.colours.soft, fontSize: 12)),
                            Text(
                              '${when(r.time, session.clock())} · ${playing == null ? span(r.seconds) : '${span(playing.at)} / ${span(playing.of)}'}',
                              style: TextStyle(color: context.colours.soft, fontSize: 12),
                            ),
                          ],
                        ),
                      ),
                      if (!_selecting) ...[
                        IconButton(icon: const Icon(Icons.folder_open, size: 19), color: context.colours.soft, tooltip: 'Show the file', onPressed: () => setState(() => _status = session.revealRecording(r.id))),
                        IconButton(
                          icon: const Icon(Icons.delete_outline, size: 19),
                          color: context.colours.soft,
                          tooltip: 'Delete $title',
                          onPressed: () {
                            setState(() => _status = null);
                            session.deleteRecordings([r.id]);
                          },
                        ),
                      ],
                    ],
                  ),
                  if (playing != null) _progress(playing, accent),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _foot(bool none) => Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: 10,
        children: [
          if (none)
            Text(
              session.recordings.isEmpty ? 'Nothing recorded yet. What you hear and what you send is saved here, so you can replay anything you missed.' : 'None of this kind.',
              style: TextStyle(color: context.colours.soft),
            ),
          Text('Kept on this computer only. Replaying plays through your speaker and never transmits.', style: TextStyle(color: context.colours.soft, fontSize: 12)),
        ],
      );

  Widget _actions() {
    final count = _chosen.length;
    return Container(
      decoration: BoxDecoration(color: context.colours.side, border: Border(top: BorderSide(color: context.colours.edge))),
      padding: const EdgeInsets.symmetric(vertical: 12),
      child: _column(Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: 8,
        children: [
          TextField(
            key: const Key('combine-name'),
            controller: _name,
            decoration: boxed(context, 'Name for the combined recording (optional)'),
            inputFormatters: [LengthLimitingTextInputFormatter(60)],
          ),
          Row(
            spacing: 8,
            children: [
              Expanded(
                child: FilledButton(
                  style: FilledButton.styleFrom(backgroundColor: context.colours.strong, foregroundColor: context.colours.onStrong, disabledBackgroundColor: context.colours.rule, disabledForegroundColor: context.colours.soft),
                  onPressed: count >= 2 ? _combine : null,
                  child: Text('Combine ($count)'),
                ),
              ),
              FilledButton(
                style: FilledButton.styleFrom(backgroundColor: context.colours.red, foregroundColor: context.colours.page, disabledBackgroundColor: context.colours.rule, disabledForegroundColor: context.colours.soft),
                onPressed: count >= 1 ? _deleteChosen : null,
                child: const Text('Delete chosen'),
              ),
            ],
          ),
        ],
      )),
    );
  }
}
