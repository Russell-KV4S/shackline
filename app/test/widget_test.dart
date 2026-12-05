// The screens against a stand-in for the engine.

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import 'package:shackline/backend.dart';
import 'package:shackline/main.dart';
import 'package:shackline/session.dart';

class FakeBackend implements Backend {
  Json saved = {'id': 0, 'groups': [], 'talk': null, 'record': false, 'remember': false, 'has_password': false};
  final started = <Json>[];
  final commands = <String>[];
  bool running = true;
  String? failure;
  bool transmitting = false;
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
    if (request['cmd'] == 'auto') listing = {...listing, 'auto': request['on']};
    return {...listing, 'count': listed.length, 'revision': 1, 'updated': null};
  }

  final sent = <Json>[];
  List<Json> notes = [];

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
    return {
        'texts': news,
        'running': running,
        'link': running ? 'online' : 'stopped',
        'error': failure,
        'log': <String>[],
        'talk_group': null,
        'transmitting': transmitting,
        'muted': false,
        'heard': heard,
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

Future<(FakeBackend, Session)> connected(WidgetTester tester, {List<Json> listed = const []}) async {
  final backend = FakeBackend()..listed = listed;
  final session = Session(backend);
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
    expect(backend.started.single, {'id': 1234567, 'password': 'throwaway', 'groups': [9990, 91], 'talk': 9990, 'record': false, 'remember': false});
    expect(find.text('Online'), findsOneWidget);
    session.shutDown();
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
    final backend = FakeBackend()..saved = {'id': 1234567, 'groups': [91], 'talk': 91, 'record': true, 'remember': true, 'has_password': true};
    final session = Session(backend);
    await tester.pumpWidget(ShacklineApp(session: session));
    await tester.pump(tick);
    expect(backend.started.single, {'id': 1234567, 'password': '', 'groups': [91], 'talk': 91, 'record': true, 'remember': true});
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
    final backend = FakeBackend()..saved = {'id': 1234567, 'groups': [91], 'talk': 91, 'record': false, 'remember': false, 'has_password': false};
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
    expect(backend.sent.single, {'cmd': 'text', 'ref': 1, 'to': 2222222, 'group': false, 'text': 'Good signal'});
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
    expect(backend.commands, isEmpty);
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
    expect(backend.sent, isEmpty);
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
}
