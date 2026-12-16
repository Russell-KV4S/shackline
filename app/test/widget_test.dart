// The screens against a stand-in for the engine.

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import 'package:shackline/backend.dart';
import 'package:shackline/main.dart';
import 'package:shackline/radio_page.dart';
import 'package:shackline/recordings.dart';
import 'package:shackline/session.dart';
import 'package:shackline/settings.dart';

class FakeBackend implements Backend {
  Json saved = {'id': 0, 'groups': [], 'talk': null, 'remember': false, 'has_password': false};
  final started = <Json>[];
  final commands = <String>[];
  bool running = true;
  String? failure;
  bool transmitting = false;
  int? left;
  int rxLevel = 0;
  int txLevel = 0;
  Json call = {'phase': 'idle', 'peer': 0, 'duplex': false, 'theirs': false};
  Json? heard;

  void incoming({bool duplex = false}) => call = {'phase': 'incoming', 'peer': 2222222, 'duplex': duplex, 'theirs': false};

  @override
  Json load() => saved;
  @override
  Json start(Json request) {
    started.add(request);
    running = true;
    return {'ok': true, 'warning': null};
  }

  /// The talkgroup list: made-up talkgroups.
  List<Json> groupsListed = [];

  /// The callsign list: made-up stations, and what was asked of it.
  List<Json> listed = [];
  final asked = <Json>[];
  Json listing = {'busy': null, 'problem': null, 'auto': true};

  @override
  Json directory(Json request) {
    asked.add(request);
    if (request['cmd'] == 'lookup') {
      final ids = request['ids'] as List;
      return {'stations': listed.where((s) => ids.contains(s['id'])).toList()};
    }
    if (request['cmd'] == 'find') {
      final text = (request['text'] as String).toUpperCase();
      return {'stations': listed.where((s) => (s['call'] as String).startsWith(text)).toList()};
    }
    if (request['cmd'] == 'names') {
      final ids = request['ids'] as List;
      return {'groups': groupsListed.where((g) => ids.contains(g['id'])).toList()};
    }
    if (request['cmd'] == 'findgroup') {
      final text = (request['text'] as String).toLowerCase();
      bool fits(Json g) => text.isEmpty || (RegExp(r'^[0-9]+$').hasMatch(text) ? '${g['id']}'.startsWith(text) : (g['name'] as String).toLowerCase().contains(text));
      return {'groups': groupsListed.where(fits).toList()};
    }
    if (request['cmd'] == 'auto') listing = {...listing, 'auto': request['on']};
    return {
      ...listing,
      'count': listed.length,
      'revision': 1,
      'updated': null,
      'groups': {'count': groupsListed.length, 'revision': 1, 'updated': null, 'busy': null, 'problem': null},
    };
  }

  /// The voice codec: there unless a test says otherwise.
  Json speech = {'ready': true, 'busy': null, 'problem': null};
  final setups = <Json>[];

  @override
  Json voice(Json request) {
    if (request['cmd'] == 'setup') {
      setups.add(request);
      speech = {'ready': false, 'busy': 'building', 'problem': null};
    }
    return speech;
  }

  /// Releases: none newer unless a test says so.
  Json release = {'version': '1.0.0', 'busy': null, 'problem': null, 'newer': null, 'checked': true, 'ready': false, 'installable': true, 'auto': false};
  final updating = <String>[];

  @override
  Json update(Json request) {
    final cmd = request['cmd'] as String;
    if (cmd != 'status') updating.add(cmd);
    if (cmd == 'download') release = {...release, 'busy': 'downloading'};
    if (cmd == 'auto') release = {...release, 'auto': request['on']};
    return release;
  }

  /// Casting: what was asked of it, and how it stands.
  Json casting = {'searching': false, 'devices': [], 'state': 'off', 'device': null, 'here': false, 'problem': null};
  final castAsked = <Json>[];

  @override
  Json cast(Json request) {
    final cmd = request['cmd'];
    if (cmd != 'status') castAsked.add(request);
    if (cmd == 'start') casting = {...casting, 'state': 'connecting', 'device': request['name']};
    if (cmd == 'stop') casting = {...casting, 'state': 'off', 'device': null};
    if (cmd == 'here') casting = {...casting, 'here': request['on']};
    return casting;
  }

  /// Backups: those in the folder, what was asked, what the window for choosing
  /// answers, and the settings a restore would put in place.
  List<Json> files = [];
  final backupAsked = <Json>[];
  Json backing = {'folder': 'somewhere', 'usual': true, 'auto': false, 'choosing': false, 'problem': null};
  Json? choice;
  Json restored = {};
  Json lookExtra = {'forgets': null, 'deletes': 0, 'keeps': 50};

  @override
  Json backup(Json request) {
    final cmd = request['cmd'];
    if (cmd != 'status') backupAsked.add(request);
    if (cmd == 'auto') backing = {...backing, 'auto': request['on']};
    if (cmd == 'folder') backing = {...backing, 'folder': request['path'] == '' ? 'somewhere' : request['path'], 'usual': request['path'] == ''};
    if (cmd == 'restore') saved = restored;
    Json? chosen;
    if (cmd == 'status' && backing['choosing'] == true) {
      backing = {...backing, 'choosing': false};
      chosen = choice;
    }
    if (cmd == 'browse') backing = {...backing, 'choosing': true};
    return {
      ...backing,
      'chosen': chosen,
      'backups': files,
      if (cmd == 'now') 'written': 'somewhere/new.json',
      if (cmd == 'look') 'found': {...?files.firstOrNull, 'path': request['path'], ...lookExtra},
    };
  }

  /// Recordings, and what was asked of them.
  List<Json> clips = [];
  Json? playing;
  int clipRevision = 1;
  bool saving = true;
  int most = 50;
  Json? recordingsReply;
  final recorded = <Json>[];

  @override
  Json recordings(Json request) {
    if (recordingsReply != null) return recordingsReply!;
    final cmd = request['cmd'];
    if (cmd != 'status' && cmd != 'list') recorded.add(request);
    if (cmd == 'play') playing = {'id': request['id'], 'at': 1.0, 'of': 4.0};
    if (cmd == 'stop') playing = null;
    if (cmd == 'delete') {
      clips = clips.where((c) => !(request['ids'] as List).contains(c['id'])).toList();
      clipRevision++;
    }
    if (cmd == 'clear') clips = [];
    return {
      'revision': clipRevision,
      'playing': playing,
      'problem': null,
      if (cmd == 'list') ...{'clips': clips, 'on': saving, 'most': most, 'folder': 'somewhere'},
    };
  }

  final sent = <Json>[];
  List<Json> notes = [];

  /// The server's answers about stations, given with the next poll.
  List<Json> presence = [];

  @override
  Json command(Json request) {
    sent.add(request);
    commands.add(request['cmd'] as String);
    return {'ok': true};
  }

  @override
  Json poll() {
    final news = notes;
    notes = [];
    final answers = presence;
    presence = [];
    return {
        'texts': news,
        'presence': answers,
        'running': running,
        'link': running ? 'online' : 'stopped',
        'error': failure,
        'log': <String>[],
        'talk_group': null,
        'transmitting': transmitting,
        'left': left,
        'muted': false,
        'heard': heard,
        'rx_level': rxLevel,
        'tx_level': txLevel,
        'call': call,
      };
  }

  @override
  Json stop() {
    commands.add('stop');
    running = false;
    return {'ok': true};
  }

  @override
  Json forget() => {'ok': true};

  final preferred = <Json>[];
  @override
  Json prefer(Json request) {
    preferred.add(request);
    return {'ok': true};
  }
}

const tick = Duration(milliseconds: 150);

Future<(FakeBackend, Session)> connected(WidgetTester tester, {List<Json> listed = const [], List<Json> groups = const [], List<Json> clips = const [], Future<void> Function(String)? browse}) async {
  final backend = FakeBackend()
    ..listed = listed
    ..groupsListed = groups
    ..clips = clips;
  final session = browse == null ? Session(backend) : Session(backend, browse: browse);
  await tester.pumpWidget(ShacklineApp(session: session));
  await tester.enterText(find.byKey(const Key('id')), '1234567');
  await tester.enterText(find.byKey(const Key('password')), 'throwaway');
  await tester.enterText(find.byKey(const Key('groups')), '9990, 91');
  await tester.ensureVisible(find.text('Connect'));
  await tester.tap(find.text('Connect'));
  await tester.pump(tick);
  return (backend, session);
}

void main() {
  setUp(() => TestWidgetsFlutterBinding.ensureInitialized().platformDispatcher.views.first
    ..physicalSize = const Size(1100, 900)
    ..devicePixelRatio = 1);

  testWidgets('will not connect without a proper ID and password', (tester) async {
    final backend = FakeBackend();
    await tester.pumpWidget(ShacklineApp(session: Session(backend)));
    await tester.enterText(find.byKey(const Key('id')), '123');
    await tester.tap(find.text('Connect'));
    await tester.pump();
    expect(find.text('Enter your 7 digit DMR ID'), findsOneWidget);
    expect(find.text('Enter the password'), findsOneWidget);
    expect(backend.started, isEmpty);
  });

  testWidgets('connects with what was typed', (tester) async {
    final (backend, session) = await connected(tester);
    expect(backend.started.single, {'id': 1234567, 'essid': 0, 'password': 'throwaway', 'groups': [9990, 91], 'talk': 9990, 'remember': false});
    expect(find.text('Online'), findsOneWidget);
    session.shutDown();
  });

  testWidgets('an ESSID is optional, sent when given and kept', (tester) async {
    final backend = FakeBackend()..saved = {'id': 1234567, 'essid': 7, 'groups': [91], 'talk': 91, 'remember': false, 'has_password': false};
    final session = Session(backend);
    await tester.pumpWidget(ShacklineApp(session: session));
    // The saved one is filled in, with two digits.
    expect(tester.widget<TextFormField>(find.byKey(const Key('essid'))).controller!.text, '07');
    await tester.enterText(find.byKey(const Key('essid')), '00');
    await tester.enterText(find.byKey(const Key('password')), 'throwaway');
    await tester.ensureVisible(find.text('Connect'));
    await tester.tap(find.text('Connect'));
    await tester.pump();
    expect(find.text('01 to 99'), findsOneWidget);
    expect(backend.started, isEmpty);
    await tester.enterText(find.byKey(const Key('essid')), '12');
    await tester.tap(find.text('Connect'));
    await tester.pump(tick);
    expect(backend.started.single['id'], 1234567);
    expect(backend.started.single['essid'], 12);
    // Logging in again, as when talkgroups change, keeps it.
    session.setGroups([91, 92]);
    expect(backend.started.last['essid'], 12);
    session.shutDown();
  });

  testWidgets('mutes and unmutes received audio, and stays muted over a new login', (tester) async {
    final (backend, session) = await connected(tester);
    expect(find.text('Sound on'), findsOneWidget);
    await tester.tap(find.byKey(const Key('sound')));
    await tester.pump();
    expect(backend.sent.last, {'cmd': 'mute', 'on': true});
    expect(find.text('Sound off'), findsOneWidget);
    session.setGroups([91]);
    await tester.pump(tick);
    expect(find.text('Sound off'), findsOneWidget);
    await tester.tap(find.byKey(const Key('sound')));
    await tester.pump();
    expect(backend.sent.last, {'cmd': 'mute', 'on': false});
    expect(find.text('Sound on'), findsOneWidget);
    // Nothing was transmitted.
    expect(backend.commands, ['mute', 'mute']);
    session.shutDown();
  });

  testWidgets('casts to a device that is picked, and stops', (tester) async {
    final (backend, session) = await connected(tester);
    backend.casting = {...backend.casting, 'devices': [{'name': 'Test TV', 'model': 'Chromecast', 'address': '192.168.1.20', 'port': 8009}]};
    // Looking only happens when asked for.
    expect(backend.castAsked, isEmpty);
    await tester.tap(find.byKey(const Key('cast')));
    await tester.pumpAndSettle();
    expect(backend.castAsked, [{'cmd': 'search'}]);
    await tester.tap(find.text('Test TV'));
    await tester.pump();
    expect(backend.castAsked.last, {'cmd': 'start', 'address': '192.168.1.20', 'port': 8009, 'name': 'Test TV'});
    expect(find.text('Connecting to Test TV…'), findsOneWidget);
    backend.casting = {...backend.casting, 'state': 'casting'};
    await tester.pump(const Duration(seconds: 1));
    expect(find.text('Casting to Test TV'), findsOneWidget);
    await tester.tap(find.byKey(const Key('cast-here')));
    await tester.pump();
    expect(backend.castAsked.last, {'cmd': 'here', 'on': true});
    await tester.tap(find.text('Stop casting'));
    await tester.pump();
    expect(backend.castAsked.last, {'cmd': 'stop'});
    expect(find.text('Stop casting'), findsNothing);
    // A failure is explained.
    backend.casting = {...backend.casting, 'problem': 'the device stopped answering'};
    await tester.enterText(find.byKey(const Key('cast-address')), '192.168.1.30');
    await tester.tap(find.widgetWithText(OutlinedButton, 'Cast'));
    await tester.pump();
    expect(backend.castAsked.last, {'cmd': 'start', 'address': '192.168.1.30', 'port': null, 'name': ''});
    expect(find.text('the device stopped answering'), findsOneWidget);
    // Casting does not transmit, and a call closes the list.
    expect(backend.commands, isEmpty);
    backend.incoming();
    await tester.pump(tick);
    await tester.pump(const Duration(seconds: 1));
    expect(find.text('Cast received audio'), findsNothing);
    session.shutDown();
  });

  testWidgets('offers a newer release, and restarts only when asked and idle', (tester) async {
    final backend = FakeBackend()..release = {'version': '1.0.0', 'busy': null, 'problem': null, 'newer': {'version': '1.0.1', 'page': 'there'}, 'checked': true, 'ready': false, 'installable': true, 'auto': false};
    var ended = 0;
    final session = Session(backend, quit: () => ended++);
    await tester.pumpWidget(ShacklineApp(session: session));
    expect(find.textContaining('Shackline 1.0.1 is out'), findsOneWidget);
    expect(backend.updating, isEmpty);
    await tester.tap(find.text('Update'));
    await tester.pump();
    expect(find.textContaining('Downloading'), findsOneWidget);
    backend.release = {...backend.release, 'busy': null, 'ready': true};
    await tester.pump(const Duration(seconds: 1));
    expect(ended, 0);
    // Connected and on the air: the restart waits.
    session.connect(id: 1234567, password: 'throwaway', groups: [91], remember: false);
    backend.transmitting = true;
    await tester.pump(tick);
    expect(find.textContaining('when you have finished'), findsOneWidget);
    await tester.tap(find.text('Restart to finish'));
    expect(backend.updating, ['download']);
    backend.transmitting = false;
    await tester.pump(tick);
    await tester.tap(find.text('Restart to finish'));
    expect(backend.updating, ['download', 'restart']);
    expect(backend.commands, ['stop']);
    expect(ended, 1);
  });

  testWidgets('a copy that cannot replace itself says where to go', (tester) async {
    final backend = FakeBackend()..release = {'version': '1.0.0', 'busy': null, 'problem': null, 'newer': {'version': '1.0.1', 'page': 'the-page'}, 'checked': true, 'ready': false, 'installable': false, 'auto': false};
    final session = Session(backend);
    await tester.pumpWidget(ShacklineApp(session: session));
    expect(find.textContaining('the-page'), findsOneWidget);
    expect(find.text('Update'), findsNothing);
  });

  testWidgets('the talk button is held to talk', (tester) async {
    final (backend, session) = await connected(tester);
    final gesture = await tester.startGesture(tester.getCenter(find.byKey(const Key('talk'))));
    await tester.pump(tick);
    expect(backend.commands, ['press']);
    await gesture.up();
    await tester.pump(tick);
    expect(backend.commands, ['press', 'release']);
    session.shutDown();
  });

  testWidgets('the signal lights show transmitting, receiving and how loud', (tester) async {
    final (backend, session) = await connected(tester);
    double level(String which) => tester.widget<FractionallySizedBox>(find.byKey(Key('$which-level'))).widthFactor!;
    // Under the sliders, above the talk button.
    expect(tester.getBottomLeft(find.byKey(const Key('mic-volume'))).dy, lessThan(tester.getTopLeft(find.byKey(const Key('tx-off'))).dy));
    expect(tester.getBottomLeft(find.byKey(const Key('tx-off'))).dy, lessThan(tester.getTopLeft(find.byKey(const Key('talk'))).dy));
    expect(find.byKey(const Key('tx-off')), findsOneWidget);
    expect(find.byKey(const Key('rx-off')), findsOneWidget);
    expect((level('tx'), level('rx')), (0, 0));

    backend
      ..transmitting = true
      ..txLevel = 60;
    await tester.pump(tick);
    expect(find.byKey(const Key('tx-on')), findsOneWidget);
    expect(find.byKey(const Key('rx-off')), findsOneWidget);
    expect((level('tx'), level('rx')), (0.6, 0));

    backend
      ..transmitting = false
      ..txLevel = 0
      ..heard = {'group': 91, 'source': 2222222, 'private': false}
      ..rxLevel = 95;
    await tester.pump(tick);
    expect(find.byKey(const Key('tx-off')), findsOneWidget);
    expect(find.byKey(const Key('rx-on')), findsOneWidget);
    expect((level('tx'), level('rx')), (0, 0.95));

    // A level with nobody heard is not shown.
    backend
      ..heard = null
      ..rxLevel = 40;
    await tester.pump(tick);
    expect(find.byKey(const Key('rx-off')), findsOneWidget);
    expect(level('rx'), 0);
    session.shutDown();
  });

  testWidgets('the space bar talks, but not while typing a number', (tester) async {
    final (backend, session) = await connected(tester);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.space);
    await tester.sendKeyRepeatEvent(LogicalKeyboardKey.space);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.space);
    expect(backend.commands, ['press', 'release']);
    backend.commands.clear();
    await tester.tap(find.byKey(const Key('number')));
    await tester.pump(tick);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.space);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.space);
    expect(backend.commands, isEmpty);
    session.shutDown();
  });

  testWidgets('dials, and offers to answer an incoming call', (tester) async {
    final (backend, session) = await connected(tester);
    await tester.enterText(find.byKey(const Key('number')), '2222222');
    await tester.tap(find.text('Call'));
    expect(backend.commands, ['call']);
    backend.commands.clear();
    backend.incoming(duplex: true);
    await tester.pump(tick);
    expect(find.text('Incoming call from 2222222'), findsOneWidget);
    expect(find.textContaining('opens your microphone'), findsOneWidget);
    // Neither the talk button nor the space bar answers.
    await tester.tap(find.byKey(const Key('talk')));
    expect(backend.commands, isEmpty);
    await tester.tap(find.text('Answer'));
    expect(backend.commands, ['answer']);
    await tester.tap(find.text('Reject'));
    expect(backend.commands, ['answer', 'hangup']);
    session.shutDown();
  });

  testWidgets('goes back to the login screen with the reason', (tester) async {
    final (backend, _) = await connected(tester);
    backend.running = false;
    backend.failure = 'login rejected: check the DMR ID and password';
    await tester.pump(tick);
    expect(find.text('login rejected: check the DMR ID and password'), findsOneWidget);
    expect(find.text('Connect'), findsOneWidget);
  });

  testWidgets('leaving a talkgroup logs in again with the same password', (tester) async {
    final (backend, session) = await connected(tester);
    await tester.tap(find.byTooltip('Leave talkgroup 91'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Stay'));
    await tester.pumpAndSettle();
    expect(backend.started, hasLength(1));
    await tester.tap(find.byTooltip('Leave talkgroup 91'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Leave'));
    await tester.pumpAndSettle();
    expect(backend.started.last['groups'], [9990]);
    expect(backend.started.last['password'], 'throwaway');
    session.shutDown();
  });

  testWidgets('the talk button can be chosen to press on and off', (tester) async {
    final (backend, session) = await connected(tester);
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();
    expect(find.text('Hold to talk: on'), findsOneWidget);
    await tester.ensureVisible(find.byKey(const Key('hold')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('hold')));
    await tester.pumpAndSettle();
    expect(find.text('Hold to talk: off'), findsOneWidget);
    expect(backend.preferred.last, {'latch': true});
    await tester.tap(find.byTooltip('Back'));
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('talk')));
    backend.transmitting = true;
    await tester.pump(tick);
    expect(backend.commands, ['press']);
    expect(find.text('TRANSMITTING: press to stop'), findsOneWidget);
    await tester.tap(find.byKey(const Key('talk')));
    backend.transmitting = false;
    await tester.pump(tick);
    expect(backend.commands, ['press', 'release']);
    session.shutDown();
  });

  testWidgets('a time limit of 180 seconds can be chosen, and is saved', (tester) async {
    final (backend, session) = await connected(tester);
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle(tick);
    await tester.ensureVisible(find.byKey(const Key('timeout')));
    await tester.pumpAndSettle(tick);
    await tester.tap(find.byKey(const Key('timeout')));
    await tester.pumpAndSettle(tick);
    await tester.tap(find.text('180 seconds').last);
    await tester.pumpAndSettle(tick);
    expect(backend.preferred.last, {'timeout': 180});
    expect(session.timeout, 180);
    session.shutDown();
  });

  testWidgets('scanning can be turned off and on from the talkgroup list', (tester) async {
    final (backend, session) = await connected(tester);
    expect(session.scan, isTrue);
    expect(find.text('Selected to transmit'), findsOneWidget);
    await tester.tap(find.byKey(const Key('scan')));
    await tester.pump(tick);
    expect(backend.preferred.last, {'scan': false});
    expect(session.scan, isFalse);
    expect(find.text('Only the Transmit group is heard.'), findsOneWidget);
    expect(find.text('Scan off'), findsOneWidget);
    // It changes what is played, not the connection, and sends nothing.
    expect(backend.started, hasLength(1));
    expect(backend.commands, isEmpty);
    await tester.tap(find.byKey(const Key('scan')));
    await tester.pump(tick);
    expect(backend.preferred.last, {'scan': true});
    expect(find.text('Only the Transmit group is heard.'), findsNothing);
    session.shutDown();
  });

  testWidgets('the volume slider sits above the talk button and is kept', (tester) async {
    final (backend, session) = await connected(tester);
    expect(session.volume, 100);
    expect(find.text('100%'), findsNWidgets(2));
    expect(tester.getBottomLeft(find.byKey(const Key('volume'))).dy, lessThan(tester.getTopLeft(find.byKey(const Key('sound'))).dy));
    await tester.drag(find.byKey(const Key('volume')), const Offset(120, 0));
    await tester.pump(tick);
    expect(session.volume, greaterThan(100));
    expect(backend.preferred.last, {'volume': session.volume});
    expect(find.text('${session.volume}%'), findsOneWidget);
    // Each on its slider and on its signal light.
    expect(find.text('RX'), findsNWidgets(2));
    expect(find.text('TX'), findsNWidgets(2));
    session.setVolume(900);
    expect(session.volume, 200);
    session.shutDown();
  });

  testWidgets('the microphone slider and options are kept', (tester) async {
    final (backend, session) = await connected(tester);
    expect((session.micVolume, session.micRumble, session.micGate, session.micLevel), (100, false, false, false));
    expect(tester.getBottomLeft(find.byKey(const Key('volume'))).dy, lessThan(tester.getTopLeft(find.byKey(const Key('mic-volume'))).dy));
    expect(tester.getBottomLeft(find.byKey(const Key('mic-volume'))).dy, lessThan(tester.getTopLeft(find.byKey(const Key('sound'))).dy));
    await tester.drag(find.byKey(const Key('mic-volume')), const Offset(150, 0));
    await tester.pump(tick);
    expect(session.micVolume, greaterThan(100));
    expect(backend.preferred.last, {'mic_volume': session.micVolume});
    session.setMicVolume(9000);
    expect(session.micVolume, 300);
    session.setMicGate(true);
    expect(backend.preferred.last, {'mic_gate': true});
    session.setMicRumble(true);
    session.setMicLevel(true);
    expect((session.micRumble, session.micGate, session.micLevel), (true, true, true));
    // Nothing is sent by changing them.
    expect(backend.commands, isEmpty);
    session.shutDown();
  });

  testWidgets('the microphone options are in the settings', (tester) async {
    final (backend, session) = await connected(tester);
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle(tick);
    for (final key in ['mic-rumble', 'mic-gate', 'mic-level']) {
      await tester.ensureVisible(find.byKey(Key(key)));
      await tester.tap(find.byKey(Key(key)));
      await tester.pump(tick);
    }
    expect((session.micRumble, session.micGate, session.micLevel), (true, true, true));
    expect(backend.preferred.last, {'mic_level': true});
    session.shutDown();
  });

  testWidgets('the microphone settings are remembered', (tester) async {
    final backend = FakeBackend();
    backend.saved = {...backend.saved, 'mic_volume': 250, 'mic_gate': true};
    final s = Session(backend);
    expect((s.micVolume, s.micGate, s.micRumble), (250, true, false));
  });

  testWidgets('the volume chosen is remembered', (tester) async {
    final backend = FakeBackend();
    backend.saved = {...backend.saved, 'volume': 150};
    expect(Session(backend).volume, 150);
    expect(Session(FakeBackend()).volume, 100);
  });

  testWidgets('scanning left off is remembered', (tester) async {
    final backend = FakeBackend();
    backend.saved = {...backend.saved, 'no_scan': true};
    expect(Session(backend).scan, isFalse);
    expect(Session(FakeBackend()).scan, isTrue);
  });

  testWidgets('the coffee button is at the top of the settings and opens the page', (tester) async {
    final opened = <String>[];
    var broken = false;
    final session = Session(FakeBackend(), browse: (url) async {
      if (broken) throw 'no browser';
      opened.add(url);
    });
    await tester.pumpWidget(ShacklineApp(session: session));
    await tester.tap(find.byTooltip('Settings'));
    await tester.pumpAndSettle(tick);
    expect(tester.getTopLeft(find.text('Support Shackline')).dy, lessThan(tester.getTopLeft(find.text('Login')).dy));
    expect(find.textContaining('build in my spare time'), findsOneWidget);
    expect(opened, isEmpty);
    await tester.tap(find.byKey(const Key('coffee')));
    await tester.pump(tick);
    expect(opened, ['https://buymeacoffee.com/RussellThomas']);
    broken = true;
    await tester.tap(find.byKey(const Key('coffee')));
    await tester.pump(tick);
    expect(find.textContaining('Could not open your browser'), findsOneWidget);
    session.shutDown();
  });

  testWidgets('the TetraX dashboard link in the menu opens the stations page', (tester) async {
    final opened = <String>[];
    var broken = false;
    final (_, session) = await connected(tester, browse: (url) async {
      if (broken) throw 'no browser';
      opened.add(url);
    });
    expect(find.byKey(const Key('dashboard')), findsOneWidget);
    expect(find.text('TetraX dashboard'), findsOneWidget);
    expect(opened, isEmpty);
    await tester.tap(find.byKey(const Key('dashboard')));
    await tester.pump(tick);
    expect(opened, ['https://tetra.freestar.network']);
    expect(find.textContaining('Could not open your browser'), findsNothing);
    broken = true;
    await tester.tap(find.byKey(const Key('dashboard')));
    await tester.pump(tick);
    expect(find.textContaining('Could not open your browser'), findsOneWidget);
    session.shutDown();
  });

  Json backupFile(int id) => {'path': 'somewhere/a.json', 'name': 'a.json', 'kind': 'automatic', 'saved': 1796488200000, 'version': '1.0.0', 'id': id, 'essid': 0, 'callsign': 'N0CALL', 'groups': [91]};

  /// Opens the settings from the login screen and scrolls to something there.
  Future<void> settingsAt(WidgetTester tester, Finder what) async {
    await tester.tap(find.byTooltip('Settings'));
    await tester.pumpAndSettle();
    await tester.ensureVisible(what);
    await tester.pumpAndSettle();
  }

  Future<void> press(WidgetTester tester, Finder what) async {
    await tester.ensureVisible(what);
    await tester.pumpAndSettle();
    await tester.tap(what);
    await tester.pump();
  }

  testWidgets('settings are backed up by hand or by themselves, where chosen', (tester) async {
    final backend = FakeBackend()..choice = {'what': 'folder', 'path': 'elsewhere'};
    await tester.pumpWidget(ShacklineApp(session: Session(backend)));
    await settingsAt(tester, find.byKey(const Key('backup-now')));
    expect(find.text('No backups in that folder yet.'), findsOneWidget);
    expect(find.textContaining('Your password is never in it'), findsOneWidget);

    await press(tester, find.byKey(const Key('backup-now')));
    expect(find.text('Backed up to somewhere/new.json'), findsOneWidget);

    await press(tester, find.byKey(const Key('backup-auto')));
    expect(backend.backupAsked.last, {'cmd': 'auto', 'on': true});

    await press(tester, find.byKey(const Key('backup-choose')));
    expect(find.text('Choose in the window that has opened.'), findsOneWidget);
    await tester.pump(const Duration(milliseconds: 300));
    expect(backend.backupAsked.last, {'cmd': 'folder', 'path': 'elsewhere'});
    expect(find.text('elsewhere'), findsOneWidget);
    expect(find.text('Choose in the window that has opened.'), findsNothing);

    await press(tester, find.text('Use the usual folder'));
    expect(backend.backupAsked.last, {'cmd': 'folder', 'path': ''});
  });

  testWidgets('a backup is restored only when agreed, and the screens take it up', (tester) async {
    final backend = FakeBackend()
      ..files = [backupFile(1234567)]
      ..restored = {'id': 1234567, 'groups': [91], 'talk': 91, 'remember': false, 'has_password': false, 'callsign': 'N0CALL', 'theme': 'nord', 'timeout': 120}
      ..lookExtra = {'forgets': 7654321, 'deletes': 3, 'keeps': 25};
    final session = Session(backend);
    await tester.pumpWidget(ShacklineApp(session: session));
    await settingsAt(tester, find.byKey(const Key('restore-a.json')));

    await tester.tap(find.byKey(const Key('restore-a.json')));
    await tester.pumpAndSettle();
    expect(find.textContaining('password saved for 7654321 is removed'), findsOneWidget);
    expect(find.textContaining('the oldest 3 will be deleted'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(backend.backupAsked.where((r) => r['cmd'] == 'restore'), isEmpty);

    await tester.tap(find.byKey(const Key('restore-a.json')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('restore-yes')));
    await tester.pumpAndSettle();
    expect(backend.backupAsked.last, {'cmd': 'restore', 'path': 'somewhere/a.json'});
    expect(find.text('Settings restored.'), findsOneWidget);
    expect((session.theme.value, session.timeout, session.callsign), ('nord', 120, 'N0CALL'));

    // The login screen underneath starts again with what was restored.
    await tester.tap(find.byTooltip('Back'));
    await tester.pumpAndSettle();
    expect(find.text('1234567'), findsOneWidget);
    expect(find.text('91'), findsOneWidget);
  });

  testWidgets('restoring disconnects first, and a file can be chosen in a window', (tester) async {
    final backend = FakeBackend()
      ..saved = {'id': 1234567, 'groups': [9990], 'talk': 9990, 'remember': true, 'has_password': true}
      ..restored = {'id': 1234567, 'groups': [91], 'talk': 91, 'remember': true, 'has_password': true}
      ..files = [backupFile(1234567)]
      ..choice = {'what': 'file', 'path': 'other/b.json'};
    final session = Session(backend);
    await tester.pumpWidget(ShacklineApp(session: session));
    await tester.pump();
    expect(session.open, isTrue);
    openSettings(tester.element(find.byType(RadioPage)), session);
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    await tester.ensureVisible(find.byKey(const Key('backup-file')));
    await tester.pump(const Duration(seconds: 1));
    await tester.tap(find.byKey(const Key('backup-file')));
    await tester.pump(const Duration(milliseconds: 300));
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.text('Shackline disconnects first.'), findsOneWidget);
    await tester.tap(find.byKey(const Key('restore-yes')));
    await tester.pump(const Duration(seconds: 1));
    expect(backend.backupAsked.last, {'cmd': 'restore', 'path': 'other/b.json'});
    expect(session.open, isFalse);
    expect(session.groups, [91]);
    await tester.pumpWidget(const SizedBox());
    session.shutDown();
  });

  testWidgets('a saved time limit is shown in the settings', (tester) async {
    final backend = FakeBackend();
    backend.saved = {...backend.saved, 'timeout': 120};
    expect(Session(backend).timeout, 120);
    expect(Session(FakeBackend()).timeout, 60);
  });

  testWidgets('the talk button counts down while transmitting', (tester) async {
    final (backend, session) = await connected(tester);
    final countdown = find.byKey(const Key('countdown'));
    expect(countdown, findsNothing);
    backend
      ..transmitting = true
      ..left = 180;
    await tester.pump(tick);
    expect(find.descendant(of: countdown, matching: find.text('3:00')), findsOneWidget);
    backend.left = 9;
    await tester.pump(tick);
    expect(find.descendant(of: countdown, matching: find.text('0:09')), findsOneWidget);
    expect(tester.takeException(), isNull);
    backend
      ..transmitting = false
      ..left = null;
    await tester.pump(tick);
    expect(countdown, findsNothing);
    session.shutDown();
  });

  testWidgets('latched, the space bar starts and stops', (tester) async {
    final (backend, session) = await connected(tester);
    session.setLatch(true);
    await tester.sendKeyEvent(LogicalKeyboardKey.space);
    expect(backend.commands, ['press']);
    backend.transmitting = true;
    await tester.pump(tick);
    await tester.sendKeyEvent(LogicalKeyboardKey.space);
    expect(backend.commands, ['press', 'release']);
    session.shutDown();
  });

  testWidgets('a latch lets go when the engine ends or never starts the transmission', (tester) async {
    final (backend, session) = await connected(tester);
    session.setLatch(true);
    // Ended by the engine, as by the time-out.
    session.talkDown();
    backend.transmitting = true;
    await tester.pump(tick);
    backend.transmitting = false;
    await tester.pump(tick);
    expect(session.held, isFalse);
    expect(backend.commands, ['press', 'release']);
    backend.commands.clear();
    // Never begun, as when the group is busy.
    session.talkDown();
    await tester.pump(const Duration(seconds: 2));
    expect(session.held, isFalse);
    expect(backend.commands, ['press', 'release']);
    session.shutDown();
  });

  testWidgets('a latch lets go when the window loses focus', (tester) async {
    final (backend, session) = await connected(tester);
    session.setLatch(true);
    session.talkDown();
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    expect(session.held, isFalse);
    expect(backend.commands, ['press', 'release']);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    session.shutDown();
  });

  testWidgets('lists who was heard and what was sent', (tester) async {
    final (backend, session) = await connected(tester);
    expect(find.text('Nobody heard yet.'), findsOneWidget);
    backend.heard = {'group': 91, 'source': 3333333, 'private': false};
    await tester.pump(tick);
    expect(find.text('now'), findsOneWidget);
    backend.heard = null;
    await tester.pump(tick);
    backend.transmitting = true;
    await tester.pump(tick);
    backend.transmitting = false;
    await tester.pump(tick);
    expect([for (final o in session.history) (o.source, o.group, o.mine, o.end != null)], [(1234567, 9990, true, true), (3333333, 91, false, true)]);
    expect(find.text('1234567 (you)'), findsOneWidget);
    // Picking a station fills in the number, without calling.
    await tester.tap(find.text('3333333'));
    expect(tester.widget<TextField>(find.byKey(const Key('number'))).controller!.text, '3333333');
    expect(backend.commands, isEmpty);
    session.shutDown();
  });

  testWidgets('connects on startup when the ID and password are saved', (tester) async {
    final backend = FakeBackend()..saved = {'id': 1234567, 'groups': [91], 'talk': 91, 'remember': true, 'has_password': true};
    final session = Session(backend);
    await tester.pumpWidget(ShacklineApp(session: session));
    await tester.pump(tick);
    expect(backend.started.single, {'id': 1234567, 'essid': 0, 'password': '', 'groups': [91], 'talk': 91, 'remember': true});
    expect(find.text('Online'), findsOneWidget);
    expect(find.text('Connect'), findsNothing);
    // Nothing is sent by connecting.
    expect(backend.commands, isEmpty);
    // The login screen is reached from the settings, and stays up.
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Change login details'));
    await tester.pumpAndSettle();
    expect(find.text('Connect'), findsOneWidget);
    expect(backend.started, hasLength(1));
  });

  testWidgets('shows the login screen when the password is not saved', (tester) async {
    final backend = FakeBackend()..saved = {'id': 1234567, 'groups': [91], 'talk': 91, 'remember': false, 'has_password': false};
    await tester.pumpWidget(ShacklineApp(session: Session(backend)));
    await tester.pump(tick);
    expect(backend.started, isEmpty);
    expect(find.text('Connect'), findsOneWidget);
  });

  testWidgets('shows the callsign beside the ID', (tester) async {
    final backend = FakeBackend();
    final session = Session(backend);
    await tester.pumpWidget(ShacklineApp(session: session));
    await tester.enterText(find.byKey(const Key('id')), '1234567');
    await tester.enterText(find.byKey(const Key('callsign')), 'n0call');
    await tester.enterText(find.byKey(const Key('password')), 'throwaway');
    await tester.ensureVisible(find.text('Connect'));
    await tester.tap(find.text('Connect'));
    await tester.pump(tick);
    expect(backend.preferred, [
      {'callsign': 'N0CALL'}
    ]);
    expect(find.textContaining('N0CALL   1234567'), findsOneWidget);
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('settings-callsign')), 'm0abc');
    await tester.tap(find.byTooltip('Back'));
    await tester.pumpAndSettle();
    expect(find.textContaining('M0ABC   1234567'), findsOneWidget);
    session.shutDown();
  });

  testWidgets('callsigns become capitals as they are typed', (tester) async {
    String shown(String key) => tester.widget<TextField>(find.byKey(Key(key))).controller!.text;
    final session = Session(FakeBackend());
    await tester.pumpWidget(ShacklineApp(session: session));
    await tester.enterText(find.byKey(const Key('callsign')), 'n0call/p');
    expect(tester.widget<TextFormField>(find.byKey(const Key('callsign'))).controller!.text, 'N0CALL/P');
    session.shutDown();
    final (_, connectedSession) = await connected(tester);
    await tester.enterText(find.byKey(const Key('number')), 'kn4vup');
    expect(shown('number'), 'KN4VUP');
    await tester.tap(find.byTooltip('Show messages'));
    await tester.pump(tick);
    await tester.enterText(find.byKey(const Key('text-to')), 'kn4vup');
    expect(shown('text-to'), 'KN4VUP');
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('settings-callsign')), 'm0abc');
    expect(shown('settings-callsign'), 'M0ABC');
    connectedSession.shutDown();
  });

  const worldwide = {'id': 91, 'name': 'Worldwide'};
  const tac = {'id': 310, 'name': 'TAC 310'};
  const chat = {'id': 3100, 'name': 'Worldwide Chat'};
  const parrot = {'id': 9990, 'name': 'Parrot'};

  testWidgets('joins a talkgroup chosen from the list', (tester) async {
    final (_, session) = await connected(tester, groups: [worldwide, tac, chat, parrot]);
    expect(find.text('Parrot'), findsOneWidget, reason: 'the menu names the talkgroups joined');
    await tester.tap(find.text('Add talkgroup'));
    await tester.pumpAndSettle();
    expect(find.text('Join a talkgroup'), findsOneWidget);
    expect(find.text('Worldwide Chat'), findsOneWidget, reason: 'all of them are listed while nothing is typed');
    await tester.enterText(find.byKey(const Key('join-group')), 'tac');
    await tester.pump();
    expect(find.text('Worldwide Chat'), findsNothing);
    await tester.tap(find.text('TAC 310'));
    await tester.pump();
    expect(tester.widget<TextField>(find.byKey(const Key('join-group'))).controller!.text, '310');
    await tester.tap(find.text('Join'));
    await tester.pumpAndSettle();
    expect(session.groups, contains(310));
    expect(find.text('TAC 310'), findsOneWidget, reason: 'and now the menu names it');
    session.shutDown();
  });

  testWidgets('a name that fits one talkgroup is enough, one that fits several is not', (tester) async {
    final (_, session) = await connected(tester, groups: [worldwide, tac, chat, parrot]);
    await tester.tap(find.text('Add talkgroup'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('join-group')), 'world');
    await tester.tap(find.text('Join'));
    await tester.pump();
    expect(find.text('Choose one of the talkgroups listed, or type its number'), findsOneWidget);
    expect(session.groups, isNot(contains(91 + 1)));
    await tester.enterText(find.byKey(const Key('join-group')), 'tac');
    await tester.tap(find.text('Join'));
    await tester.pumpAndSettle();
    expect(session.groups, contains(310));
    session.shutDown();
  });

  testWidgets('a number can still be typed, with no list', (tester) async {
    final (_, session) = await connected(tester);
    await tester.tap(find.text('Add talkgroup'));
    await tester.pumpAndSettle();
    expect(find.textContaining('talkgroup list is not loaded'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('join-group')), '4242');
    await tester.tap(find.text('Join'));
    await tester.pumpAndSettle();
    expect(session.groups, contains(4242));
    session.shutDown();
  });

  testWidgets('messages to a talkgroup can name it too', (tester) async {
    final (_, session) = await connected(tester, groups: [worldwide, tac, chat, parrot]);
    await tester.tap(find.byTooltip('Show messages'));
    await tester.pump(tick);
    await tester.tap(find.text('Talkgroup'));
    await tester.pump(tick);
    await tester.enterText(find.byKey(const Key('text')), 'hello');
    bool ready() => tester.widget<FilledButton>(find.widgetWithText(FilledButton, 'Send message')).onPressed != null;
    await tester.enterText(find.byKey(const Key('text-to')), 'nonsense');
    await tester.pump();
    expect(ready(), isFalse);
    await tester.enterText(find.byKey(const Key('text-to')), 'tac');
    await tester.pump();
    expect(ready(), isTrue, reason: 'one talkgroup fits');
    await tester.enterText(find.byKey(const Key('text-to')), 'world');
    await tester.pump();
    expect(ready(), isFalse, reason: 'two fit');
    session.shutDown();
  });

  testWidgets('the menu and the messages can be hidden and shown', (tester) async {
    final (backend, session) = await connected(tester);
    expect(find.text('Talkgroups'), findsOneWidget);
    await tester.tap(find.byTooltip('Hide menu'));
    await tester.pump(tick);
    expect(find.text('Talkgroups'), findsNothing);
    expect(backend.preferred.last, {'hide_menu': true});
    await tester.tap(find.byTooltip('Show menu'));
    await tester.pump(tick);
    expect(find.text('Talkgroups'), findsOneWidget);
    expect(find.byKey(const Key('text')), findsNothing);
    await tester.tap(find.byTooltip('Show messages'));
    await tester.pump(tick);
    expect(find.byKey(const Key('text')), findsOneWidget);
    expect(backend.preferred.last, {'messages': true});
    await tester.tap(find.byTooltip('Close messages'));
    await tester.pump(tick);
    expect(find.byKey(const Key('text')), findsNothing);
    session.shutDown();
  });

  testWidgets('sends a message and follows its delivery', (tester) async {
    final (backend, session) = await connected(tester);
    await tester.tap(find.byTooltip('Show messages'));
    await tester.pump(tick);
    await tester.enterText(find.byKey(const Key('text-to')), '2222222');
    await tester.enterText(find.byKey(const Key('text')), 'Good signal');
    await tester.pump();
    // Typing a space is not talking.
    await tester.sendKeyEvent(LogicalKeyboardKey.space);
    expect(backend.commands, isEmpty);
    await tester.tap(find.text('Send message'));
    await tester.pump(tick);
    expect(backend.sent.where((r) => r['cmd'] != 'query').single, {'cmd': 'text', 'ref': 1, 'to': 2222222, 'group': false, 'text': 'Good signal'});
    expect(find.text('Sending'), findsOneWidget);
    backend.notes = [
      {'kind': 'sent', 'ref': 1}
    ];
    await tester.pump(tick);
    expect(find.text('Sent'), findsOneWidget);
    backend.notes = [
      {'kind': 'delivered', 'ref': 1}
    ];
    await tester.pump(tick);
    expect(find.text('Delivered'), findsOneWidget);
    session.shutDown();
  });

  testWidgets('counts messages that arrive unseen, and replies to them', (tester) async {
    final (backend, session) = await connected(tester);
    backend.notes = [
      {'kind': 'received', 'from': 3333333, 'to': 91, 'group': true, 'text': 'CQ CQ'}
    ];
    await tester.pump(tick);
    expect(session.unread, 1);
    await tester.tap(find.byTooltip('Show messages'));
    await tester.pump(tick);
    expect(session.unread, 0);
    expect(find.text('CQ CQ'), findsOneWidget);
    await tester.tap(find.text('Reply'));
    await tester.pump();
    expect(tester.widget<TextField>(find.byKey(const Key('text-to'))).controller!.text, '91');
    expect(backend.commands.where((c) => c != 'query'), isEmpty);
    session.shutDown();
  });

  testWidgets('offers recent stations to write to, marked on or not', (tester) async {
    final (backend, session) = await connected(tester);
    backend.notes = [
      {'kind': 'received', 'from': 3333333, 'to': 1234567, 'group': false, 'text': 'Hello'},
      {'kind': 'received', 'from': 4444444, 'to': 91, 'group': true, 'text': 'CQ'},
    ];
    await tester.pump(tick);
    // Nothing is asked while the panel is closed.
    expect(backend.commands, isEmpty);
    await tester.tap(find.byTooltip('Show messages'));
    await tester.pump(tick);
    expect((backend.sent.where((r) => r['cmd'] == 'query').single['ids'] as List).toSet(), {4444444, 3333333});
    expect(find.byKey(const Key('recent-4444444')), findsOneWidget);
    expect(find.byKey(const Key('recent-3333333')), findsOneWidget);
    expect(find.byTooltip('On now'), findsNothing);
    backend.presence = [
      {'id': 3333333, 'on': true, 'call': 'M0ABC'},
      {'id': 4444444, 'on': false, 'call': null},
    ];
    await tester.pump(tick);
    expect(find.byTooltip('On now'), findsOneWidget);
    expect(find.byTooltip('Not on now'), findsOneWidget);
    // The server's callsign stands in where there is no list.
    expect(find.descendant(of: find.byKey(const Key('recent-3333333')), matching: find.text('M0ABC')), findsOneWidget);
    // Asked about again only after a minute.
    await tester.pump(tick);
    await tester.pump(tick);
    expect(backend.commands.where((c) => c == 'query').length, 1);
    await tester.tap(find.byKey(const Key('recent-3333333')));
    await tester.pump();
    expect(tester.widget<TextField>(find.byKey(const Key('text-to'))).controller!.text, '3333333');
    expect(find.byKey(const Key('recent-stations')), findsNothing);
    session.shutDown();
  });

  testWidgets('a call brings the settings screen down', (tester) async {
    final (backend, session) = await connected(tester);
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();
    backend.incoming();
    await tester.pump(tick);
    await tester.pumpAndSettle();
    expect(find.text('Incoming call from 2222222'), findsOneWidget);
    session.shutDown();
  });

  testWidgets('fits a narrow window, with the menu over the screen', (tester) async {
    tester.view.physicalSize = const Size(400, 780);
    final (_, session) = await connected(tester);
    expect(find.text('Talkgroups'), findsNothing);
    await tester.tap(find.byTooltip('Show menu'));
    await tester.pump(tick);
    expect(find.text('Talkgroups'), findsOneWidget);
    await tester.tap(find.text('91'));
    await tester.pump(tick);
    expect(find.text('Talkgroups'), findsNothing);
    expect(find.text('Hold to talk on TG 91'), findsOneWidget);
    await tester.tap(find.byTooltip('Show messages'));
    await tester.pump(tick);
    expect(tester.takeException(), isNull);
    session.shutDown();
  });

  const people = [
    {'id': 1234567, 'call': 'N0CALL', 'name': 'Alex Example', 'place': 'Springfield'},
    {'id': 2222222, 'call': 'M0ABC', 'name': 'Sam Sample', 'place': 'Town, England'},
    {'id': 3333333, 'call': 'G0XYZ', 'name': 'Jo', 'place': ''},
    {'id': 3333334, 'call': 'G0XYZ', 'name': 'Jo', 'place': ''},
  ];

  testWidgets('shows callsigns from the list for the IDs heard', (tester) async {
    final (backend, session) = await connected(tester, listed: people);
    // The user's own, found from the ID.
    expect(find.textContaining('N0CALL   1234567'), findsOneWidget);
    backend.heard = {'group': 91, 'source': 2222222, 'private': false};
    await tester.pump(tick);
    expect(find.text('M0ABC'), findsNWidgets(2));
    expect(find.text('Sam Sample · 2222222 · Town, England'), findsOneWidget);
    expect(find.text('Sam Sample · 2222222'), findsOneWidget);
    expect(find.byTooltip('Message M0ABC'), findsOneWidget);
    backend.heard = {'group': 91, 'source': 4444444, 'private': false};
    await tester.pump(tick);
    // Not listed: the number stands.
    expect(find.text('4444444'), findsNWidgets(2));
    backend.incoming();
    await tester.pump(tick);
    expect(find.text('Incoming call from M0ABC'), findsOneWidget);
    session.shutDown();
  });

  testWidgets('calls a station by its callsign', (tester) async {
    final (backend, session) = await connected(tester, listed: people);
    await tester.enterText(find.byKey(const Key('number')), 'm0abc');
    await tester.pump(tick);
    expect(find.text('Sam Sample · 2222222'), findsOneWidget);
    await tester.tap(find.text('Call'));
    await tester.pump(tick);
    expect(backend.sent.single, {'cmd': 'call', 'id': 2222222, 'duplex': false});
    // One callsign with two IDs: the user says which.
    backend.sent.clear();
    await tester.enterText(find.byKey(const Key('number')), 'G0XYZ');
    await tester.pump(tick);
    await tester.tap(find.text('Call'));
    await tester.pump(tick);
    // Only asked whether the two are on.
    expect(backend.sent.single['cmd'], 'query');
    expect((backend.sent.single['ids'] as List).toSet(), {3333333, 3333334});
    backend.sent.clear();
    await tester.tap(find.text('G0XYZ  3333334'));
    await tester.pump(tick);
    await tester.tap(find.text('Call'));
    await tester.pump(tick);
    expect(backend.sent.single, {'cmd': 'call', 'id': 3333334, 'duplex': false});
    session.shutDown();
  });

  testWidgets('looks after the callsign list from the settings', (tester) async {
    final (backend, session) = await connected(tester);
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();
    expect(find.text('No list yet, so stations show as numbers.'), findsOneWidget);
    backend.listing = {'busy': 'downloading', 'problem': null, 'auto': true};
    await tester.ensureVisible(find.text('Update now'));
    await tester.tap(find.text('Update now'));
    await tester.pump(tick);
    expect(backend.asked.map((a) => a['cmd']), contains('update'));
    expect(find.text('Downloading the list. This can take a minute.'), findsOneWidget);
    backend.listing = {'busy': null, 'problem': 'the site answered HTTP 403', 'auto': true};
    await tester.pump(const Duration(milliseconds: 600));
    expect(find.text('Last attempt failed: the site answered HTTP 403'), findsOneWidget);
    await tester.ensureVisible(find.byKey(const Key('list-auto')));
    await tester.tap(find.byKey(const Key('list-auto')));
    await tester.pump(tick);
    expect(backend.asked.last, {'cmd': 'auto', 'on': false});
    await tester.enterText(find.byKey(const Key('list-file')), 'somewhere/user.csv');
    await tester.ensureVisible(find.text('Import file'));
    await tester.tap(find.text('Import file'));
    await tester.pump(tick);
    expect(backend.asked.last, {'cmd': 'import', 'path': 'somewhere/user.csv'});
    session.shutDown();
  });

  Json clip(String id, {bool sent = false, int source = 2222222, bool unheard = false}) => {
        'id': id,
        'time': DateTime(2026, 1, 2, 10, int.parse(id)).millisecondsSinceEpoch,
        'sent': sent,
        'combined': false,
        'private': false,
        'group': 91,
        'source': sent ? 1234567 : source,
        'seconds': 4.0,
        'size': 64044,
        'unheard': unheard,
        'title': '',
      };

  Future<(FakeBackend, Session)> recordingsOpen(WidgetTester tester) async {
    final (backend, session) = await connected(tester, clips: [clip('3', sent: true), clip('2', unheard: true), clip('1', source: 3333333)]);
    await tester.tap(find.byTooltip('Recordings'));
    await tester.pumpAndSettle();
    return (backend, session);
  }

  testWidgets('replays recordings, and stops on leaving', (tester) async {
    final (backend, session) = await recordingsOpen(tester);
    expect(find.text('Last received'), findsOneWidget);
    expect(find.text('You → TG 91'), findsOneWidget);
    // The newest received is the one offered first, and listed.
    expect(find.text('2222222 on TG 91'), findsNWidgets(2));
    await tester.tap(find.byTooltip('Play 3333333 on TG 91'));
    await tester.pump(tick);
    expect(backend.recorded.last, {'cmd': 'play', 'id': '1'});
    expect(find.textContaining('0:01 / 0:04'), findsOneWidget);
    await tester.tap(find.byTooltip('Stop 3333333 on TG 91'));
    await tester.pump(tick);
    expect(backend.recorded.last, {'cmd': 'stop'});
    await tester.tap(find.byTooltip('Replay last'));
    await tester.pump(tick);
    await tester.tap(find.byTooltip('Back'));
    await tester.pumpAndSettle();
    expect(backend.recorded.last, {'cmd': 'stop'});
    // Listening again transmits nothing.
    expect(backend.sent, isEmpty);
    session.shutDown();
  });

  testWidgets('filters, combines and deletes recordings', (tester) async {
    final (backend, session) = await recordingsOpen(tester);
    await tester.tap(find.text('Sent'));
    await tester.pump();
    expect(find.byTooltip('Play 3333333 on TG 91'), findsNothing);
    expect(find.byTooltip('Play You → TG 91'), findsOneWidget);
    await tester.tap(find.text('All'));
    await tester.pump();
    await tester.tap(find.text('Select'));
    await tester.pump();
    await tester.tap(find.text('Choose all'));
    await tester.pump();
    expect(find.text('3 chosen (0:12)'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('combine-name')), 'Club net');
    await tester.tap(find.text('Combine (3)'));
    await tester.pump(tick);
    expect(backend.recorded.last, {'cmd': 'combine', 'ids': ['3', '2', '1'], 'title': 'Club net'});
    await tester.tap(find.byTooltip('Delete You → TG 91'));
    await tester.pump(tick);
    expect(backend.recorded.last, {'cmd': 'delete', 'ids': ['3']});
    expect(find.byTooltip('Play You → TG 91'), findsNothing);
    await tester.tap(find.text('Clear'));
    await tester.pump();
    await tester.tap(find.text('Keep them'));
    await tester.pump();
    expect(session.recordings, hasLength(2));
    await tester.tap(find.text('Clear'));
    await tester.pump();
    await tester.tap(find.text('Delete all'));
    await tester.pump(tick);
    expect(session.recordings, isEmpty);
    session.shutDown();
  });

  testWidgets('talking or a call ends a replay', (tester) async {
    final (backend, session) = await connected(tester, clips: [clip('1')]);
    session.replay('1');
    await tester.pump(tick);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.space);
    await tester.pump(tick);
    expect(backend.playing, isNull);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.space);
    session.replay('1');
    await tester.tap(find.byTooltip('Recordings'));
    await tester.pumpAndSettle();
    backend.incoming();
    await tester.pump(tick);
    await tester.pumpAndSettle();
    expect(backend.playing, isNull);
    expect(find.text('Incoming call from 2222222'), findsOneWidget);
    session.shutDown();
  });

  testWidgets('asks before keeping fewer recordings', (tester) async {
    final (backend, session) = await connected(tester, clips: [for (var n = 10; n < 40; n++) clip('$n')]);
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();
    await tester.ensureVisible(find.byKey(const Key('saving')));
    await tester.tap(find.byKey(const Key('saving')));
    await tester.pump();
    expect(backend.preferred.last, {'record': false});
    await tester.ensureVisible(find.byKey(const Key('keep')));
    await tester.tap(find.byKey(const Key('keep')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('25').last);
    await tester.pumpAndSettle();
    expect(find.text('The oldest 5 will be deleted.'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(backend.preferred.last, {'record': false});
    session.shutDown();
  });

  testWidgets('sets up voice before it will connect', (tester) async {
    final backend = FakeBackend()
      ..speech = {'ready': false, 'busy': null, 'problem': null}
      ..saved = {'id': 1234567, 'groups': [9990], 'talk': 9990, 'remember': true, 'has_password': true};
    final session = Session(backend);
    await tester.pumpWidget(ShacklineApp(session: session));
    await tester.pump(tick);
    // Not even on startup, with everything else known.
    expect(backend.started, isEmpty);
    expect(find.text('Set up voice first'), findsOneWidget);
    await tester.ensureVisible(find.text('Connect'));
    await tester.tap(find.text('Connect'));
    await tester.pump(tick);
    expect(backend.started, isEmpty);
    await tester.ensureVisible(find.text('Set up voice'));
    await tester.tap(find.text('Set up voice'));
    await tester.pump(tick);
    expect(backend.setups, hasLength(1));
    expect(find.text('Building the codec…'), findsOneWidget);
    backend.speech = {'ready': false, 'busy': null, 'problem': 'no network'};
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.text('That did not work: no network'), findsOneWidget);
    await tester.ensureVisible(find.text('Try again'));
    await tester.tap(find.text('Try again'));
    backend.speech = {'ready': true, 'busy': null, 'problem': null};
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.text('Set up voice first'), findsNothing);
    await tester.ensureVisible(find.text('Connect'));
    await tester.tap(find.text('Connect'));
    await tester.pump(tick);
    expect(backend.started, hasLength(1));
    session.shutDown();
  });

  testWidgets('space bar still talks and unkeys after unfocusing a text field', (tester) async {
    final (backend, session) = await connected(tester);
    session.setLatch(true);
    await tester.enterText(find.byKey(const Key('number')), '2345678');
    // Tapping outside calls primaryFocus?.unfocus().
    await tester.tapAt(const Offset(500, 300));
    await tester.pump(tick);

    await tester.sendKeyDownEvent(LogicalKeyboardKey.space);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.space);
    await tester.pump(tick);
    expect(backend.commands, ['press']);

    await tester.sendKeyDownEvent(LogicalKeyboardKey.space);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.space);
    await tester.pump(tick);
    expect(backend.commands, ['press', 'release']);
    session.shutDown();
  });

  testWidgets('space bar mutes in full duplex and ignores disabled states', (tester) async {
    final (backend, session) = await connected(tester);
    backend.call = {'phase': 'incoming', 'peer': 2345678, 'duplex': false, 'theirs': false};
    await tester.pump(tick);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.space);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.space);
    await tester.pump(tick);
    expect(backend.commands, isEmpty);

    backend.call = {'phase': 'connected', 'peer': 2345678, 'duplex': true, 'theirs': false};
    await tester.pump(tick);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.space);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.space);
    await tester.pump(tick);
    expect(backend.commands, ['talk']);
    session.shutDown();
  });

  testWidgets('Session.release sends release when transmitting even if held is false', (tester) async {
    final (backend, session) = await connected(tester);
    backend.transmitting = true;
    await tester.pump(tick);
    expect(session.held, isFalse);
    expect(session.transmitting, isTrue);
    session.release();
    expect(backend.commands, ['release']);
    session.shutDown();
  });

  testWidgets('incoming call dismisses stacked Settings and Recordings pages', (tester) async {
    final (backend, session) = await connected(tester);
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle(tick);
    await tester.ensureVisible(find.text('Open recordings'));
    await tester.tap(find.text('Open recordings'));
    await tester.pumpAndSettle(tick);
    expect(find.text('Recordings'), findsOneWidget);

    backend.incoming();
    await tester.pumpAndSettle(tick);
    expect(find.byType(RecordingsPage), findsNothing);
    expect(find.byType(SettingsPage), findsNothing);
    expect(find.text('Answer'), findsOneWidget);
    session.shutDown();
  });

  test('Session.checkWebUrl allows only http(s) URLs with a host', () {
    Session.checkWebUrl('https://tetra.freestar.network/#stations');
    for (final bad in ['', 'file:///C:/Windows/win.ini', 'ms-settings:about', r'\\host\share', 'https://']) {
      expect(() => Session.checkWebUrl(bad), throwsArgumentError, reason: bad);
    }
  });

  testWidgets('MessagePanel fits 800x600 with 8 recent stations', (tester) async {
    tester.view
      ..physicalSize = const Size(800, 600)
      ..devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final (backend, session) = await connected(tester);
    for (var i = 1; i <= 8; i++) {
      backend.notes.add({'kind': 'received', 'from': 2000000 + i, 'to': 1234567, 'group': false, 'text': 'hi $i'});
    }
    await tester.pump(tick);
    await tester.tap(find.byTooltip('Show messages'));
    await tester.pumpAndSettle(tick);
    expect(find.byKey(const Key('recent-stations')), findsOneWidget);
    session.shutDown();
  });

  testWidgets('StationField ignores 12-digit numbers without FFI lookup error', (tester) async {
    final (backend, session) = await connected(tester, listed: [
      {'id': 2345678, 'call': 'N0CALL', 'name': 'Alex', 'place': 'US'},
    ]);
    await tester.enterText(find.byKey(const Key('number')), '123456789012');
    await tester.pump(tick);
    expect(session.error, isNull);
    expect(backend.asked.where((r) => r['cmd'] == 'lookup' && (r['ids'] as List).any((id) => (id as int) > 0xffffff)), isEmpty);
    session.shutDown();
  });

  testWidgets('LoginPage Enter does not connect when voice is not ready', (tester) async {
    final backend = FakeBackend()..speech = {'ready': false, 'busy': null, 'problem': null};
    final session = Session(backend);
    await tester.pumpWidget(ShacklineApp(session: session));
    await tester.enterText(find.byKey(const Key('id')), '1234567');
    await tester.enterText(find.byKey(const Key('password')), 'throwaway');
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.pump(tick);
    expect(backend.started, isEmpty);
    session.shutDown();
  });

  testWidgets('RecordingsPage shows replayProblem when delete fails', (tester) async {
    final backend = FakeBackend()
      ..clips = [
        {'id': 'a', 'time': 1796342400000, 'sent': false, 'private': false, 'group': 91, 'source': 2345678, 'seconds': 5, 'size': 80044, 'unheard': true, 'combined': false, 'title': ''},
      ];
    final session = Session(backend);
    await tester.pumpWidget(ShacklineApp(session: session));
    await tester.tap(find.byTooltip('Recordings'));
    await tester.pumpAndSettle(tick);
    await tester.tap(find.text('Select'));
    await tester.pump(tick);
    await tester.tap(find.text('Choose all'));
    await tester.pump(tick);
    backend.recordingsReply = {'error': 'disk locked'};
    await tester.tap(find.text('Delete chosen'));
    await tester.pump(tick);
    expect(find.text('disk locked'), findsOneWidget);
    expect(find.textContaining('Deleted'), findsNothing);
    session.shutDown();
  });

  test('Session caps log at 500 lines and stops error timers', () {
    final backend = FakeBackend()..recordingsReply = {'error': 'boom'};
    final session = Session(backend);
    for (var i = 0; i < 600; i++) {
      session.refreshRecordings();
    }
    expect(session.log.length, 500);
    session.shutDown();
  });
}
