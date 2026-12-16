/// What the screens show, kept up to date by asking the engine many times a second.
library;

import 'dart:async';
import 'dart:io' show Platform, Process, ProcessStartMode, exit;

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'backend.dart';

enum Phase { idle, calling, ringing, incoming, answering, connected }

class CallState {
  const CallState({this.phase = Phase.idle, this.peer = 0, this.duplex = false, this.theirs = false});

  factory CallState.from(Json? j) => j == null
      ? const CallState()
      : CallState(
          phase: Phase.values.asNameMap()[j['phase']] ?? Phase.idle,
          peer: j['peer'] as int? ?? 0,
          duplex: j['duplex'] == true,
          theirs: j['theirs'] == true,
        );

  final Phase phase;
  final int peer;
  final bool duplex;

  /// The other side has the turn (half duplex).
  final bool theirs;
}

class Heard {
  const Heard(this.group, this.source, this.private);

  final int group;
  final int source;
  final bool private;
}

/// One over: somebody heard, or something this station sent.
class Over {
  Over({required this.start, required this.source, required this.group, required this.private, required this.mine});

  final DateTime start;

  /// Who spoke.
  final int source;

  /// The talkgroup, or for an individual call the other station.
  final int group;
  final bool private;
  final bool mine;

  /// Absent while it is going on.
  DateTime? end;
}

enum TextState { received, sending, sent, delivered, failed }

/// A text message, in or out.
class TextMessage {
  TextMessage({required this.time, required this.other, required this.group, required this.text, required this.state, this.ref = 0, this.to = 0});

  final DateTime time;

  /// For a message received, who sent it; for one of ours, where it went.
  final int other;

  /// The talkgroup it was received on, if not sent to us alone.
  final int to;

  /// [other] (ours) or [to] (received) is a talkgroup.
  final bool group;

  /// Absent if it is in a form we cannot read.
  final String? text;
  final int ref;
  TextState state;

  /// Why it was not delivered.
  String? why;

  bool get mine => state != TextState.received;
}

/// What the callsign list says about an ID.
class Person {
  const Person(this.id, this.call, this.name, this.place);

  factory Person.from(Json j) => Person(j['id'] as int, j['call'] as String, j['name'] as String? ?? '', j['place'] as String? ?? '');

  final int id;
  final String call;
  final String name;
  final String place;
}

/// A talkgroup in FreeSTAR's list.
class Group {
  const Group(this.id, this.name);

  factory Group.from(Json j) => Group(j['id'] as int, j['name'] as String? ?? '');

  final int id;
  final String name;
}

/// What the server last said about a station: whether it is on the network.
class Presence {
  const Presence(this.on, this.call, this.at);

  final bool on;

  /// The callsign the server gave, if any.
  final String? call;
  final DateTime at;
}

/// Whether the voice codec is on this computer, and how setting it up is going.
class Voice {
  const Voice({this.ready = false, this.busy, this.problem});

  factory Voice.from(Json j) => Voice(ready: j['ready'] == true, busy: j['busy'] as String?, problem: j['problem'] as String?);

  final bool ready;
  /// The step under way: compiler, source, building or checking.
  final String? busy;
  final String? problem;
}

/// How the callsign list stands.
class Listing {
  const Listing({this.count = 0, this.updated, this.busy, this.problem, this.auto = true});

  factory Listing.from(Json j) => Listing(
        count: j['count'] as int? ?? 0,
        updated: j['updated'] == null ? null : DateTime.fromMillisecondsSinceEpoch((j['updated'] as int) * 1000),
        busy: j['busy'] as String?,
        problem: j['problem'] as String?,
        auto: j['auto'] != false,
      );

  final int count;
  final DateTime? updated;

  /// "loading", "downloading", "importing", or nothing.
  final String? busy;
  final String? problem;

  /// It updates by itself.
  final bool auto;
}

/// A saved over, heard or sent.
class Recording {
  Recording.from(Json j)
      : id = j['id'] as String,
        time = DateTime.fromMillisecondsSinceEpoch(j['time'] as int? ?? 0),
        sent = j['sent'] == true,
        combined = j['combined'] == true,
        private = j['private'] == true,
        group = j['group'] as int? ?? 0,
        source = j['source'] as int? ?? 0,
        seconds = (j['seconds'] as num? ?? 0).toDouble(),
        size = j['size'] as int? ?? 0,
        unheard = j['unheard'] == true,
        title = j['title'] as String? ?? '';

  final String id;
  final DateTime time;
  final bool sent;

  /// Joined from others.
  final bool combined;

  /// An individual call.
  final bool private;

  /// The talkgroup, or the other station; zero if mixed.
  final int group;

  /// Who spoke; zero if more than one.
  final int source;
  final double seconds;
  final int size;

  /// Received and not yet replayed.
  final bool unheard;

  /// A name given to a combined recording.
  final String title;
}

/// The recording being replayed, and how far it has got, in seconds.
class Replaying {
  const Replaying(this.id, this.at, this.of);

  final String id;
  final double at;
  final double of;
}

/// How things stand with newer releases of Shackline.
class Updates {
  const Updates({this.version = '', this.newer, this.page = '', this.busy, this.problem, this.checked = false, this.ready = false, this.installable = false, this.auto = false});

  factory Updates.from(Json j) {
    final newer = j['newer'] as Json?;
    return Updates(
      version: j['version'] as String? ?? '',
      newer: newer?['version'] as String?,
      page: newer?['page'] as String? ?? '',
      busy: j['busy'] as String?,
      problem: j['problem'] as String?,
      checked: j['checked'] == true,
      ready: j['ready'] == true,
      installable: j['installable'] == true,
      auto: j['auto'] == true,
    );
  }

  /// The version running.
  final String version;

  /// A later version that is out, and its page.
  final String? newer;
  final String page;

  /// `checking` or `downloading`.
  final String? busy;
  final String? problem;

  /// Whether the list of releases has been seen since the program started.
  final bool checked;

  /// Fetched, and waiting for a restart.
  final bool ready;

  /// A copy built from source cannot replace itself.
  final bool installable;

  /// Looks by itself.
  final bool auto;

  Updates failed(String why) => Updates(version: version, newer: newer, page: page, problem: why, checked: checked, ready: ready, installable: installable, auto: auto);
}

/// A device that received audio can be cast to.
class CastDevice {
  const CastDevice(this.name, this.model, this.address, this.port);

  factory CastDevice.from(Json j) => CastDevice(j['name'] as String, j['model'] as String? ?? '', j['address'] as String, j['port'] as int);

  final String name;
  final String model;
  final String address;
  final int port;
}

/// How casting stands.
class CastStatus {
  const CastStatus({this.searching = false, this.devices = const [], this.state = 'off', this.device, this.here = false, this.problem});

  factory CastStatus.from(Json j) => CastStatus(
        searching: j['searching'] == true,
        devices: [for (final d in j['devices'] as List? ?? const []) CastDevice.from(d as Json)],
        state: j['state'] as String? ?? 'off',
        device: j['device'] as String?,
        here: j['here'] == true,
        problem: j['problem'] as String?,
      );

  final bool searching;
  final List<CastDevice> devices;

  /// `off`, `connecting` or `casting`.
  final String state;

  /// The device being cast to.
  final String? device;

  /// Also play on this computer while casting.
  final bool here;

  /// Why the last search or session failed.
  final String? problem;

  bool get active => state != 'off';

  CastStatus failed(String why) => CastStatus(searching: searching, devices: devices, state: state, device: device, here: here, problem: why);
}

/// A file of saved settings. It never holds a password.
class BackupFile {
  BackupFile.from(Json j)
      : path = j['path'] as String,
        name = j['name'] as String? ?? '',
        kind = j['kind'] as String? ?? 'manual',
        saved = DateTime.fromMillisecondsSinceEpoch(j['saved'] as int? ?? 0),
        version = j['version'] as String? ?? '',
        id = j['id'] as int? ?? 0,
        callsign = j['callsign'] as String? ?? '',
        groups = List<int>.from(j['groups'] as List? ?? const []),
        forgets = j['forgets'] as int?,
        deletes = j['deletes'] as int? ?? 0,
        keeps = j['keeps'] as int? ?? 0;

  final String path;
  final String name;

  /// `manual`, `automatic`, `previous` or `before-restore`.
  final String kind;
  final DateTime saved;

  /// The version of Shackline that wrote it.
  final String version;
  final int id;
  final String callsign;
  final List<int> groups;

  /// What restoring it would cost, when asked: a saved password for this ID,
  /// and this many of the oldest recordings, keeping [keeps].
  final int? forgets;
  final int deletes;
  final int keeps;
}

/// How backing up the settings stands.
class Backups {
  const Backups({this.folder = '', this.usual = true, this.auto = false, this.choosing = false, this.files = const [], this.problem, this.note});

  factory Backups.from(Json j, {String? note}) => Backups(
        folder: j['folder'] as String? ?? '',
        usual: j['usual'] != false,
        auto: j['auto'] == true,
        choosing: j['choosing'] == true,
        files: [for (final f in j['backups'] as List? ?? const []) BackupFile.from(f as Json)],
        problem: j['problem'] as String?,
        note: note,
      );

  final String folder;

  /// No folder has been chosen.
  final bool usual;

  /// A backup is kept up to date as the settings change.
  final bool auto;

  /// The system's window for choosing is up.
  final bool choosing;

  /// Those in the folder, newest first.
  final List<BackupFile> files;
  final String? problem;

  /// What was last done.
  final String? note;

  Backups failed(String why) => Backups(folder: folder, usual: usual, auto: auto, files: files, problem: why);
}

class Session extends ChangeNotifier {
  Session(this.backend, {this.clock = DateTime.now, this.quit = _end, this.browse = _openPage}) {
    _read();
    _askVoice({'cmd': 'status'});
    _askList({'cmd': 'status'});
    refreshRecordings();
    _askUpdate({'cmd': 'status'});
  }

  /// Takes in the saved settings.
  void _read() {
    try {
      final saved = backend.load();
      id = saved['id'] as int? ?? 0;
      essid = saved['essid'] as int? ?? 0;
      groups = List<int>.from(saved['groups'] as List? ?? const []);
      talkGroup = saved['talk'] as int?;
      remember = saved['remember'] == true;
      hasPassword = saved['has_password'] == true;
      latch = saved['latch'] == true;
      callsign = saved['callsign'] as String? ?? '';
      menuOpen = saved['hide_menu'] != true;
      messagesOpen = saved['messages'] == true;
      final seconds = saved['timeout'] as int? ?? 0;
      timeout = seconds > 0 ? seconds : 60;
      scan = saved['no_scan'] != true;
      volume = (saved['volume'] as int? ?? 100).clamp(0, 200);
      micVolume = (saved['mic_volume'] as int? ?? 100).clamp(0, 300);
      micRumble = saved['mic_rumble'] == true;
      micGate = saved['mic_gate'] == true;
      micLevel = saved['mic_level'] == true;
      final chosen = saved['theme'] as String? ?? '';
      theme.value = chosen.isEmpty ? 'system' : chosen;
    } catch (e) {
      error = 'Cannot read the settings: $e';
    }
  }

  static void _end() => exit(0);

  /// Ends the program, for an update to be installed.
  final void Function() quit;

  /// Opens a web page in the computer's own browser.
  final Future<void> Function(String url) browse;

  @visibleForTesting
  static void checkWebUrl(String url) {
    final uri = Uri.tryParse(url);
    if (uri == null || (uri.scheme != 'https' && uri.scheme != 'http') || uri.host.isEmpty) {
      throw ArgumentError('Refused address: $url');
    }
  }

  static Future<void> _openPage(String url) async {
    checkWebUrl(url);
    final (program, arguments) = Platform.isWindows
        ? ('rundll32', ['url.dll,FileProtocolHandler', url])
        : (Platform.isMacOS ? 'open' : 'xdg-open', [url]);
    await Process.start(program, arguments, mode: ProcessStartMode.detached);
  }

  /// Where a tip for the author can be left.
  static const supportPage = 'https://buymeacoffee.com/RussellThomas';

  /// FreeSTAR's live dashboard of registered stations on TetraX.
  static const dashboardPage = 'https://tetra.freestar.network';

  static const _every = Duration(milliseconds: 100);
  static const _listEvery = Duration(milliseconds: 500);
  static const _voiceEvery = Duration(milliseconds: 300);
  static const _updateEvery = Duration(milliseconds: 500);
  static const _castEvery = Duration(milliseconds: 500);
  static const _replayEvery = Duration(milliseconds: 100);
  static const _chooseEvery = Duration(milliseconds: 200);
  static const _ringEvery = Duration(seconds: 3);
  static const _logLength = 500;
  static const _historyLength = 200;
  static const _textLength = 200;
  /// Longest text message, as the engine counts it.
  static const longestText = 160;
  /// Polls to wait for a latched press to put us on the air.
  static const _patience = 10;

  /// How often a station is asked about, how long an answer is believed, and how
  /// many stations are offered in the message panel.
  static const presenceEvery = Duration(seconds: 60);
  static const _presenceKept = Duration(minutes: 3);
  static const _askedMost = 50;
  static const recentMost = 8;

  final Backend backend;
  final DateTime Function() clock;

  /// Newest first. Kept while the program runs, for one DMR ID.
  final List<Over> history = [];
  Over? _received;
  Over? _sent;

  // Settings.
  int id = 0;

  /// ESSID suffix added to the login name, 1 to 99; zero for none.
  int essid = 0;
  List<int> groups = [];
  bool remember = false;
  bool hasPassword = false;

  /// The talk button is pressed to start and again to stop, instead of held.
  bool latch = false;

  /// Shown beside the DMR ID.
  String callsign = '';

  /// The transmit time-out in seconds, and those offered.
  int timeout = 60;
  static const timeouts = [30, 60, 90, 120, 180];

  /// Listen to every joined talkgroup; otherwise only to the one chosen to
  /// transmit on.
  bool scan = true;

  /// How loud received audio is played, in percent. Over 100 is a gain.
  int volume = 100;

  /// How loud the microphone is, in percent, and what is done to its sound. Nothing
  /// is as installed.
  int micVolume = 100;
  bool micRumble = false;
  bool micGate = false;
  bool micLevel = false;

  /// The colour theme's name, or "system" to follow the computer. Apart from
  /// the rest, so that only a change of theme redraws the whole app.
  final theme = ValueNotifier('system');

  /// The side menu and the message panel, as the user left them.
  bool menuOpen = true;
  bool messagesOpen = false;

  /// Oldest first. Kept while the program runs, for one DMR ID.
  final List<TextMessage> texts = [];

  /// Messages that arrived while their panel was closed.
  int unread = 0;
  int _nextRef = 1;

  // The callsign list.
  Listing listing = const Listing();

  /// The list of talkgroup names, kept like the callsign list.
  Listing groupListing = const Listing();

  Voice voice = const Voice();
  Timer? _voiceTimer;

  Updates updates = const Updates();
  Timer? _updateTimer;
  Timer? _dailyTimer;

  CastStatus cast = const CastStatus();
  Timer? _castTimer;

  Backups backups = const Backups();
  Timer? _chooseTimer;

  /// A backup file chosen in the system's window, waiting to be offered.
  String? chosenBackup;

  /// Counts restores, so that screens holding old settings start again.
  int restores = 0;
  int _revision = 0;
  final Map<int, Person?> _people = {};
  int _groupRevision = 0;
  final Map<int, String?> _groupNames = {};

  /// What the server said about stations, and when each was last asked about.
  /// Kept while the program runs, for one DMR ID.
  final Map<int, Presence> presence = {};
  final Map<int, DateTime> _asked = {};
  Timer? _listTimer;

  // Recordings.
  /// Newest first.
  List<Recording> recordings = [];

  /// Whether what is heard and sent is being saved.
  bool saving = true;
  int recordingsMost = 50;
  String recordingsFolder = '';
  Replaying? replaying;

  /// Why the last replay or change to the recordings failed.
  String? replayProblem;
  int _recordingsRevision = 0;
  Timer? _replayTimer;

  /// Kept only while the program runs, to reconnect when talkgroups change.
  String _password = '';

  // The connection.
  bool open = false;
  bool online = false;
  String? error;
  int? talkGroup;
  bool transmitting = false;

  /// Seconds before the time-out ends this transmission.
  int? left;
  bool muted = false;
  Heard? heard;

  /// How loud received audio is, and what we send: 0 to 100 on a dB scale, for the
  /// lights under the volume sliders. Received audio is measured before the RX
  /// volume; what we send, after the TX volume and the microphone options.
  int rxLevel = 0;
  int txLevel = 0;
  CallState call = const CallState();
  final List<String> log = [];

  /// Received audio is muted. Not saved: the program always starts with sound.
  bool silenced = false;

  /// The talk button is down: held, or latched.
  bool held = false;
  bool _wentOut = false;
  int _waited = 0;

  Timer? _timer;
  Timer? _ring;

  bool get hasUnheard => recordings.any((r) => r.unheard);

  void refreshRecordings() => _askRecordings({'cmd': 'list'});

  /// Plays a recording, or stops it if it is the one playing.
  void replay(String id) {
    if (replaying?.id == id) return stopReplay();
    _askRecordings({'cmd': 'play', 'id': id});
    // Playing it marks it as heard.
    if (replayProblem == null) refreshRecordings();
  }

  void stopReplay() {
    if (replaying != null) _askRecordings({'cmd': 'stop'});
  }

  void deleteRecordings(List<String> ids) {
    _askRecordings({'cmd': 'delete', 'ids': ids});
    refreshRecordings();
  }

  void clearRecordings() {
    _askRecordings({'cmd': 'clear'});
    refreshRecordings();
  }

  /// Returns why not, if they could not be combined.
  String? combineRecordings(List<String> ids, String title) {
    _askRecordings({'cmd': 'combine', 'ids': ids, 'title': title});
    final problem = replayProblem;
    refreshRecordings();
    return problem;
  }

  /// Shows the file in the file manager; returns why not.
  String? revealRecording(String id) {
    _askRecordings({'cmd': 'reveal', 'id': id});
    return replayProblem;
  }

  void setSaving(bool on) {
    saving = on;
    _prefer({'record': on});
  }

  void setRecordingsMost(int most) {
    recordingsMost = most;
    _prefer({'recordings': most});
    refreshRecordings();
  }

  /// Asks about the recordings, and keeps asking while one is playing. Trouble
  /// here is kept apart from the connection's [error].
  void _askRecordings(Json request) {
    Json reply;
    try {
      reply = backend.recordings(request);
    } catch (e) {
      reply = {'error': '$e'};
    }
    final refused = reply['error'] as String?;
    final problem = refused ?? reply['problem'] as String?;
    if (problem != null) _log(problem);
    // A question about progress must not wipe out the answer to something asked.
    if (request['cmd'] != 'status' && request['cmd'] != 'list' || problem != null) replayProblem = problem;
    if (refused != null) {
      replaying = null;
      _replayTimer?.cancel();
      _replayTimer = null;
      notifyListeners();
      return;
    }
    final clips = reply['clips'] as List?;
    if (clips != null) {
      recordings = [for (final c in clips) Recording.from(c as Json)];
      saving = reply['on'] != false;
      recordingsMost = reply['most'] as int? ?? recordingsMost;
      recordingsFolder = reply['folder'] as String? ?? '';
      _recordingsRevision = reply['revision'] as int? ?? 0;
    }
    final p = reply['playing'] as Json?;
    replaying = p == null ? null : Replaying(p['id'] as String, (p['at'] as num).toDouble(), (p['of'] as num).toDouble());
    if (replaying != null) {
      _replayTimer ??= Timer.periodic(_replayEvery, (_) => _askRecordings({'cmd': 'status'}));
    } else {
      _replayTimer?.cancel();
      _replayTimer = null;
    }
    notifyListeners();
  }

  /// Who an ID belongs to, if the list says.
  Person? who(int id) {
    if (listing.count == 0 || id <= 0 || id > 0xffffff) return null;
    if (_people.containsKey(id)) return _people[id];
    final found = _stations({'cmd': 'lookup', 'ids': [id]});
    if (_people.length >= 2000) _people.clear();
    return _people[id] = found.firstOrNull;
  }

  /// A station's callsign, or failing that its number.
  String label(int id) => who(id)?.call ?? presence[id]?.call ?? '$id';

  /// Whether a station is on the network, as the server last said; null if not
  /// known or no longer fresh.
  bool? isOn(int id) {
    final p = presence[id];
    return p == null || clock().difference(p.at) > _presenceKept ? null : p.on;
  }

  /// Asks the server whether these stations are on, leaving out any asked about
  /// in the last minute. It sends nothing on air; the answers come with a poll.
  void ask(Iterable<int> ids) {
    if (!online) return;
    final now = clock();
    final due = ids
        .where((i) => i >= 1 && i <= 0xffffff && i != id)
        .where((i) => _asked[i] == null || now.difference(_asked[i]!) >= presenceEvery)
        .toSet()
        .take(_askedMost)
        .toList();
    if (due.isEmpty) return;
    for (final i in due) {
      _asked[i] = now;
    }
    _send({'cmd': 'query', 'ids': due});
  }

  /// Stations worked or heard, newest first: who sent or was sent a message, who
  /// was heard, who was called. Not talkgroups, and not this station.
  List<int> get recentStations {
    final seen = <(DateTime, int)>[
      for (final m in texts)
        if (!(m.mine && m.group)) (m.time, m.other),
      for (final o in history)
        if (!o.mine) (o.start, o.source) else if (o.private) (o.start, o.group),
    ]..sort((a, b) => b.$1.compareTo(a.$1));
    final out = <int>[];
    for (final (_, i) in seen) {
      if (i > 0 && i != id && !out.contains(i)) out.add(i);
      if (out.length == recentMost) break;
    }
    return out;
  }

  /// The user's own callsign: as typed, or else as listed for the ID.
  String get shownCallsign => callsign.isNotEmpty ? callsign : who(id)?.call ?? '';

  /// Stations whose callsign starts with [text].
  List<Person> find(String text) => listing.count == 0 || text.trim().length < 3 ? const [] : _stations({'cmd': 'find', 'text': text.trim()});

  /// The ID meant by what was typed: a number, or a callsign that has just one.
  int? resolve(String text) {
    final value = text.trim().toUpperCase();
    if (RegExp(r'^[0-9]+$').hasMatch(value)) {
      final n = int.tryParse(value);
      return n != null && n >= 1 && n <= 0xffffff ? n : null;
    }
    final exact = find(value).where((p) => p.call == value).toList();
    return exact.length == 1 ? exact.single.id : null;
  }

  /// What a talkgroup is called, if the list says.
  String? groupName(int group) {
    if (groupListing.count == 0 || group <= 0 || group > 0xffffff) return null;
    if (_groupNames.containsKey(group)) return _groupNames[group];
    final found = _groups({'cmd': 'names', 'ids': [group]});
    if (_groupNames.length >= 2000) _groupNames.clear();
    return _groupNames[group] = found.firstOrNull?.name;
  }

  /// Talkgroups for what was typed: a number, or part of a name. Nothing typed
  /// gives the whole list.
  List<Group> findGroups(String text) => groupListing.count == 0 ? const [] : _groups({'cmd': 'findgroup', 'text': text.trim()});

  /// The talkgroup meant by what was typed: a number, or a name that fits just
  /// one talkgroup (or is exactly one's name).
  int? resolveGroup(String text) {
    final value = text.trim();
    if (RegExp(r'^[0-9]+$').hasMatch(value)) {
      final n = int.tryParse(value);
      return n != null && n >= 1 && n <= 0xffffff ? n : null;
    }
    if (value.isEmpty) return null;
    final found = findGroups(value);
    final exact = found.where((g) => g.name.toLowerCase() == value.toLowerCase()).toList();
    if (exact.length == 1) return exact.single.id;
    return found.length == 1 ? found.single.id : null;
  }

  void updateGroups() => _askList({'cmd': 'updategroups'});

  List<Group> _groups(Json request) {
    final reply = _guard(() => backend.directory(request));
    return [for (final g in reply?['groups'] as List? ?? const []) Group.from(g as Json)];
  }

  void updateList() => _askList({'cmd': 'update'});
  void importList(String path) => _askList({'cmd': 'import', 'path': path});
  void setListAuto(bool on) => _askList({'cmd': 'auto', 'on': on});

  List<Person> _stations(Json request) {
    final reply = _guard(() => backend.directory(request));
    return [for (final s in reply?['stations'] as List? ?? const []) Person.from(s as Json)];
  }

  /// Asks about the list, and keeps asking while it is being worked on.
  void _askList(Json request) {
    final reply = _guard(() => backend.directory(request));
    if (reply != null) {
      listing = Listing.from(reply);
      final revision = reply['revision'] as int? ?? 0;
      if (revision != _revision) {
        _revision = revision;
        _people.clear();
      }
      final groups = reply['groups'];
      if (groups is Map<String, dynamic>) {
        groupListing = Listing.from(groups);
        final groupRevision = groups['revision'] as int? ?? 0;
        if (groupRevision != _groupRevision) {
          _groupRevision = groupRevision;
          _groupNames.clear();
        }
      }
    } else {
      listing = Listing(count: listing.count, updated: listing.updated, busy: null, problem: error, auto: listing.auto);
      groupListing = Listing(count: groupListing.count, updated: groupListing.updated, busy: null, problem: error);
    }
    if (reply != null && (listing.busy != null || groupListing.busy != null)) {
      _listTimer ??= Timer.periodic(_listEvery, (_) => _askList({'cmd': 'status'}));
    } else {
      _listTimer?.cancel();
      _listTimer = null;
    }
    notifyListeners();
  }

  /// Connects with what is set; returns false and sets [error] if it cannot.
  bool connect({required int id, int? essid, String password = '', required List<int> groups, int? talk, required bool remember}) {
    final suffix = essid ?? this.essid;
    final unique = groups.toSet().toList();
    final chosen = unique.contains(talk) ? talk : unique.firstOrNull;
    final secret = password.isNotEmpty ? password : (id == this.id ? _password : '');
    final reply = _guard(() => backend.start({
          'id': id,
          'essid': suffix,
          'password': secret,
          'groups': unique,
          'talk': chosen,
          'remember': remember,
        }));
    if (reply == null) {
      _closed();
      notifyListeners();
      return false;
    }
    if (id != this.id) {
      history.clear();
      texts.clear();
      presence.clear();
      _asked.clear();
      unread = 0;
      hasPassword = false;
    }
    _password = secret;
    this.id = id;
    this.essid = suffix;
    this.groups = unique;
    this.remember = remember;
    if (!remember) hasPassword = false;
    _clear();
    talkGroup = chosen;
    error = reply['warning'] as String?;
    open = true;
    _timer ??= Timer.periodic(_every, (_) => poll());
    notifyListeners();
    return true;
  }

  /// Connects at once if the ID and password are already saved, so that the
  /// login screen is only needed when something is missing.
  void connectSaved() {
    if (!voice.ready || open || id < 1000000 || !remember || !hasPassword) return;
    connect(id: id, groups: groups, talk: talkGroup, remember: remember);
  }

  /// Changing talkgroups means logging in again.
  void setGroups(List<int> next, {int? talk}) {
    connect(id: id, groups: next, talk: talk ?? talkGroup, remember: remember);
  }

  void disconnect() {
    release();
    _guard(backend.stop);
    poll();
    error = null;
    _closed();
    // Whatever was being heard has just been saved.
    refreshRecordings();
    notifyListeners();
  }

  /// Looks for Cast devices on the local network.
  void searchCast() => _askCast({'cmd': 'search'});

  /// Plays what is received on a device too. It sends nothing to the radio network.
  void startCast(String address, {int? port, String name = ''}) => _askCast({'cmd': 'start', 'address': address, 'port': port, 'name': name});

  void stopCast() => _askCast({'cmd': 'stop'});

  void setCastHere(bool on) => _askCast({'cmd': 'here', 'on': on});

  /// Asks about casting, and keeps asking while there is anything to follow.
  void _askCast(Json request) {
    Json reply;
    try {
      reply = backend.cast(request);
    } catch (e) {
      reply = {'error': '$e'};
    }
    final refused = reply['error'] as String?;
    if (refused != null) {
      _log(refused);
      cast = cast.failed(refused);
      _castTimer?.cancel();
      _castTimer = null;
    } else {
      cast = CastStatus.from(reply);
      if (cast.active || cast.searching) {
        _castTimer ??= Timer.periodic(_castEvery, (_) => _askCast({'cmd': 'status'}));
      } else {
        _castTimer?.cancel();
        _castTimer = null;
      }
    }
    notifyListeners();
  }

  void refreshBackups() => _askBackup({'cmd': 'status'});

  void setBackupAuto(bool on) => _askBackup({'cmd': 'auto', 'on': on});

  /// An empty path means the usual folder.
  void setBackupFolder(String path) => _askBackup({'cmd': 'folder', 'path': path});

  /// Puts up the system's window to choose the folder, or a file to restore.
  void chooseBackup({required bool file}) => _askBackup({'cmd': 'browse', 'what': file ? 'file' : 'folder'});

  void backUpNow() => _askBackup({'cmd': 'now'});

  /// What a file holds and what restoring it would cost; nothing if it cannot
  /// be used, with the reason in [backups].
  BackupFile? lookAtBackup(String path) {
    final found = _askBackup({'cmd': 'look', 'path': path})?['found'] as Json?;
    return found == null ? null : BackupFile.from(found);
  }

  /// Disconnects, and replaces the settings with those in the file. Returns
  /// false if it could not.
  bool restoreBackup(String path) {
    if (engaged) return false;
    if (open) disconnect();
    final before = id;
    if (_askBackup({'cmd': 'restore', 'path': path}) == null) return false;
    _password = '';
    error = null;
    _read();
    if (id != before) {
      history.clear();
      texts.clear();
      presence.clear();
      _asked.clear();
      unread = 0;
    }
    restores++;
    refreshRecordings();
    _askList({'cmd': 'status'});
    _askUpdate({'cmd': 'status'});
    return true;
  }

  /// Asks about backups, and keeps asking while the system's window is up.
  /// Trouble here is shown with them, not as the connection's.
  Json? _askBackup(Json request) {
    Json reply;
    try {
      reply = backend.backup(request);
    } catch (e) {
      reply = {'error': '$e'};
    }
    final refused = reply['error'] as String?;
    if (refused != null) {
      _log(refused);
      backups = backups.failed(refused);
    } else {
      final written = reply['written'] as String?;
      final note = written != null
          ? 'Backed up to $written'
          : switch (request['cmd']) {
              'restore' => 'Settings restored.',
              'status' => backups.note,
              _ => null,
            };
      backups = Backups.from(reply, note: note);
    }
    if (backups.choosing) {
      _chooseTimer ??= Timer.periodic(_chooseEvery, (_) => _askBackup({'cmd': 'status'}));
    } else {
      _chooseTimer?.cancel();
      _chooseTimer = null;
    }
    final chosen = refused == null ? reply['chosen'] as Json? : null;
    if (chosen != null) {
      if (chosen['what'] == 'folder') {
        setBackupFolder(chosen['path'] as String);
      } else {
        chosenBackup = chosen['path'] as String;
      }
    }
    notifyListeners();
    return refused == null ? reply : null;
  }

  /// Looks for a newer release now.
  void checkForUpdate() => _askUpdate({'cmd': 'check'});

  void setUpdateAuto(bool on) => _askUpdate({'cmd': 'auto', 'on': on});

  void downloadUpdate() => _askUpdate({'cmd': 'download'});

  /// On the air, or in a call: not a time to restart.
  bool get engaged => transmitting || held || call.phase != Phase.idle;

  /// Starts the installer, closes the connection properly and ends the program.
  void restartToUpdate() {
    if (engaged || !_askUpdate({'cmd': 'restart'})) return;
    shutDown();
    quit();
  }

  /// Asks about releases, and keeps asking while one is being looked for or
  /// fetched. Trouble here is shown with the update, not as the connection's.
  bool _askUpdate(Json request) {
    Json reply;
    try {
      reply = backend.update(request);
    } catch (e) {
      reply = {'error': '$e'};
    }
    final refused = reply['error'] as String?;
    if (refused != null) {
      _log(refused);
      updates = updates.failed(refused);
    } else {
      updates = Updates.from(reply);
    }
    if (updates.busy != null) {
      _updateTimer ??= Timer.periodic(_updateEvery, (_) => _askUpdate({'cmd': 'status'}));
    } else {
      _updateTimer?.cancel();
      _updateTimer = null;
    }
    // A program left running still hears of new releases.
    if (updates.auto) {
      _dailyTimer ??= Timer.periodic(const Duration(days: 1), (_) => checkForUpdate());
    } else {
      _dailyTimer?.cancel();
      _dailyTimer = null;
    }
    notifyListeners();
    return refused == null;
  }

  /// Fetches ETSI's codec and a compiler, and builds the codec on this computer.
  void setUpVoice() => _askVoice({'cmd': 'setup'});

  void _askVoice(Json request) {
    final reply = _guard(() => backend.voice(request));
    if (reply != null) {
      voice = Voice.from(reply);
    } else {
      voice = Voice(ready: voice.ready, busy: null, problem: error);
    }
    if (voice.busy != null) {
      _voiceTimer ??= Timer.periodic(_voiceEvery, (_) => _askVoice({'cmd': 'status'}));
    } else {
      _voiceTimer?.cancel();
      _voiceTimer = null;
    }
    notifyListeners();
  }

  void forgetPassword() {
    if (_guard(backend.forget) != null) {
      hasPassword = false;
      remember = false;
      _password = '';
    }
    notifyListeners();
  }

  void setLatch(bool value) {
    release();
    latch = value;
    _prefer({'latch': value});
  }

  /// Returns false if it is not a callsign.
  bool setCallsign(String text) {
    final value = text.trim().toUpperCase();
    if (value == callsign) return true;
    if (value.length > 12 || !RegExp(r'^[A-Z0-9/-]*$').hasMatch(value)) return false;
    callsign = value;
    _prefer({'callsign': value});
    return true;
  }

  void setTimeLimit(int seconds) {
    timeout = seconds;
    _prefer({'timeout': seconds});
  }

  /// Changes how loud received audio is, at once; it sends nothing.
  void setVolume(int percent) {
    final value = percent.clamp(0, 200);
    if (value == volume) return;
    volume = value;
    _prefer({'volume': value});
  }

  /// Changes how loud the microphone is, at once; it sends nothing.
  void setMicVolume(int percent) {
    final value = percent.clamp(0, 300);
    if (value == micVolume) return;
    micVolume = value;
    _prefer({'mic_volume': value});
  }

  void setMicRumble(bool on) {
    micRumble = on;
    _prefer({'mic_rumble': on});
  }

  void setMicGate(bool on) {
    micGate = on;
    _prefer({'mic_gate': on});
  }

  void setMicLevel(bool on) {
    micLevel = on;
    _prefer({'mic_level': on});
  }

  /// Changes what is played at once; it sends nothing.
  void setScan(bool on) {
    scan = on;
    _prefer({'scan': on});
  }

  void setTheme(String name) {
    theme.value = name;
    _prefer({'theme': name});
  }

  void setMenuOpen(bool value) {
    menuOpen = value;
    _prefer({'hide_menu': !value});
  }

  void setMessagesOpen(bool value) {
    messagesOpen = value;
    if (value) unread = 0;
    _prefer({'messages': value});
  }

  void _prefer(Json change) {
    _guard(() => backend.prefer(change));
    notifyListeners();
  }

  /// Sends a text message to a station, or to a talkgroup.
  void sendText(int to, String text, {required bool group}) {
    if (!online || text.trim().isEmpty) return;
    final message = TextMessage(time: clock(), other: to, group: group, text: text.trim(), state: TextState.sending, ref: _nextRef++);
    _keep(message);
    if (_guard(() => backend.command({'cmd': 'text', 'ref': message.ref, 'to': to, 'group': group, 'text': message.text})) == null) {
      message.state = TextState.failed;
      message.why = error;
    }
    notifyListeners();
  }

  void _keep(TextMessage message) {
    texts.add(message);
    if (texts.length > _textLength) texts.removeAt(0);
  }

  /// Takes in what the engine says about text messages.
  void _hear(List<Json> notes) {
    for (final n in notes) {
      if (n['kind'] == 'received') {
        final group = n['group'] == true;
        _keep(TextMessage(time: clock(), other: n['from'] as int, to: group ? n['to'] as int : 0, group: group, text: n['text'] as String?, state: TextState.received));
        if (!messagesOpen) {
          unread++;
          SystemSound.play(SystemSoundType.alert);
        }
        continue;
      }
      final message = texts.where((m) => m.mine && m.ref == n['ref']).firstOrNull;
      if (message == null) continue;
      switch (n['kind']) {
        case 'sent':
          // A report can overtake this.
          if (message.state == TextState.sending) message.state = TextState.sent;
        case 'delivered':
          message.state = TextState.delivered;
          message.why = null;
        case 'failed':
          message.state = TextState.failed;
          message.why = n['why'] as String?;
      }
    }
  }

  /// The talk button or space bar going down.
  void talkDown() => latch && held ? release() : press();

  /// And coming up, which means nothing to a latched button.
  void talkUp() {
    if (!latch) release();
  }

  void press() {
    if (held) return;
    // A replay must not be picked up and transmitted.
    stopReplay();
    held = true;
    _wentOut = false;
    _waited = 0;
    _send({'cmd': 'press'});
    notifyListeners();
  }

  void release() {
    final duplex = call.phase == Phase.connected && call.duplex;
    if (!held && !(transmitting && !duplex)) return;
    final sent = _send({'cmd': 'release'});
    if (sent || !transmitting) held = false;
    notifyListeners();
  }

  /// Mute and unmute, in full duplex.
  void toggleMute() => _send({'cmd': 'talk'});
  /// Mutes or unmutes what is received. It sends nothing.
  void toggleSound() {
    if (_guard(() => backend.command({'cmd': 'mute', 'on': !silenced})) != null) silenced = !silenced;
    notifyListeners();
  }

  void dial(int peer, {bool duplex = false}) => _send({'cmd': 'call', 'id': peer, 'duplex': duplex});
  void answer() => _send({'cmd': 'answer'});
  void hangUp() => _send({'cmd': 'hangup'});

  void selectGroup(int group) {
    talkGroup = group;
    _send({'cmd': 'group', 'id': group});
    notifyListeners();
  }

  /// Ends the connection as the program closes.
  void shutDown() {
    stopReplay();
    _replayTimer?.cancel();
    _replayTimer = null;
    _listTimer?.cancel();
    _listTimer = null;
    _voiceTimer?.cancel();
    _voiceTimer = null;
    _updateTimer?.cancel();
    _updateTimer = null;
    _dailyTimer?.cancel();
    _dailyTimer = null;
    _castTimer?.cancel();
    _castTimer = null;
    _chooseTimer?.cancel();
    _chooseTimer = null;
    _timer?.cancel();
    _timer = null;
    _ring?.cancel();
    _ring = null;
    if (open) _guard(backend.stop);
    open = false;
    _password = '';
  }

  @override
  void dispose() {
    shutDown();
    theme.dispose();
    super.dispose();
  }

  void _log(String line) {
    log.add(line);
    if (log.length > _logLength) log.removeRange(0, log.length - _logLength);
  }

  void poll() {
    final s = _guard(backend.poll);
    if (s == null) return;
    final lines = List<String>.from(s['log'] as List? ?? const []);
    log.addAll(lines);
    if (log.length > _logLength) log.removeRange(0, log.length - _logLength);
    final saved = s['recordings'] as int?;
    if (saved != null && saved != _recordingsRevision) refreshRecordings();
    final notes = [for (final n in s['texts'] as List? ?? const []) n as Json];
    _hear(notes);
    final answers = [for (final p in s['presence'] as List? ?? const []) p as Json];
    for (final p in answers) {
      presence[p['id'] as int] = Presence(p['on'] == true, p['call'] as String?, clock());
    }
    final h = s['heard'] as Json?;
    final next = CallState.from(s['call'] as Json?);
    final wasOnline = online;
    final before = (transmitting, left, muted, talkGroup, heard?.source, heard?.group, heard?.private, call.phase, call.peer, call.duplex, call.theirs, open, rxLevel, txLevel);

    online = s['link'] == 'online';
    transmitting = s['transmitting'] == true;
    left = s['left'] as int?;
    muted = s['muted'] == true;
    talkGroup = s['talk_group'] as int? ?? talkGroup;
    heard = h == null ? null : Heard(h['group'] as int, h['source'] as int, h['private'] == true);
    rxLevel = (s['rx_level'] as num? ?? 0).toInt().clamp(0, 100);
    txLevel = (s['tx_level'] as num? ?? 0).toInt().clamp(0, 100);
    _ringFor(next.phase);
    call = next;
    _note();
    _unlatch();
    if (online && remember) hasPassword = true;
    if (open && s['running'] == false) {
      error = s['error'] as String?;
      _closed();
    }
    final after = (transmitting, left, muted, talkGroup, heard?.source, heard?.group, heard?.private, call.phase, call.peer, call.duplex, call.theirs, open, rxLevel, txLevel);
    // While the message panel is open, keep what it offers up to date.
    if (online && messagesOpen) ask(recentStations);
    if (lines.isNotEmpty || notes.isNotEmpty || answers.isNotEmpty || before != after || online != wasOnline) notifyListeners();
  }

  /// A latch must not outlast its transmission, or a later press would only
  /// "stop" what is not there. If the engine ended it (time-out, the channel taken,
  /// the call over) or never began it, let go.
  void _unlatch() {
    if (!latch || !held || call.duplex) return;
    if (transmitting) {
      _wentOut = true;
    } else if (_wentOut || ++_waited >= _patience) {
      release();
      notifyListeners();
    }
  }

  /// Brings [history] up to date with who is speaking.
  void _note() {
    final h = heard;
    _received = _follow(_received, h == null ? null : Over(start: clock(), source: h.source, group: h.group, private: h.private, mine: false));
    // In full duplex both sides are open all along: the call is the other side's entry.
    final talking = transmitting && !call.duplex;
    final private = call.phase == Phase.connected;
    final to = private ? call.peer : talkGroup;
    _sent = _follow(_sent, !talking || to == null ? null : Over(start: clock(), source: id, group: to, private: private, mine: true));
  }

  /// Keeps [current] going if [now] is more of the same; otherwise ends it and begins [now].
  Over? _follow(Over? current, Over? now) {
    if (current != null && now != null && current.source == now.source && current.group == now.group && current.private == now.private) return current;
    current?.end = clock();
    if (now != null) {
      history.insert(0, now);
      if (history.length > _historyLength) history.removeLast();
    }
    return now;
  }

  void _ringFor(Phase phase) {
    if (phase != Phase.incoming) {
      _ring?.cancel();
      _ring = null;
    } else if (_ring == null) {
      // The ringing must be heard.
      stopReplay();
      SystemSound.play(SystemSoundType.alert);
      _ring = Timer.periodic(_ringEvery, (_) => SystemSound.play(SystemSoundType.alert));
    }
  }

  bool _send(Json request) => _guard(() => backend.command(request)) != null;

  /// Runs a request; a refusal or failure becomes a line in the log.
  Json? _guard(Json Function() request) {
    try {
      final reply = request();
      final refused = reply['error'];
      if (refused is String && !reply.containsKey('running')) {
        error = refused;
        _log(refused);
        return null;
      }
      return reply;
    } catch (e) {
      error = '$e';
      _log('$e');
      return null;
    }
  }

  void _clear() {
    online = false;
    transmitting = false;
    left = null;
    muted = false;
    held = false;
    heard = null;
    rxLevel = 0;
    txLevel = 0;
    _ringFor(Phase.idle);
    call = const CallState();
    _note();
  }

  void _closed() {
    _timer?.cancel();
    _timer = null;
    open = false;
    _password = '';
    stopReplay();
    _clear();
    // Nothing more will be received to cast.
    if (cast.active) _askCast({'cmd': 'stop'});
  }
}
