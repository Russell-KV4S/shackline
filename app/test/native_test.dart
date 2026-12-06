// The real engine, called from Dart. It does not connect to anything.
//
// Skipped unless SHACKLINE_DATA_DIR is set (so the user's settings are left alone)
// and the folder holding shackline_engine.dll is on the PATH.

import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:shackline/backend.dart';

void main() {
  final skip = Platform.environment.containsKey('SHACKLINE_DATA_DIR') ? false : 'SHACKLINE_DATA_DIR is not set';

  test('requests and replies cross the C interface', () {
    final engine = NativeBackend();
    expect(engine.load(), containsPair('has_password', false));
    expect(engine.poll(), containsPair('link', 'stopped'));
    expect(engine.command({'cmd': 'press'})['error'], 'not connected');
    expect(engine.start({'id': 12, 'password': 'x'})['error'], contains('7 digits'));
    expect(engine.start({'id': 1234567, 'password': ''})['error'], 'a password is needed');
    expect(engine.stop(), containsPair('ok', true));
    expect(engine.prefer({'latch': true}), containsPair('ok', true));
    expect(engine.load(), containsPair('latch', true));

    expect(engine.prefer({'timeout': 180}), containsPair('ok', true));
    expect(engine.load(), containsPair('timeout', 180));

    expect(engine.prefer({'scan': false}), containsPair('ok', true));
    expect(engine.load(), containsPair('no_scan', true));
    expect(engine.prefer({'scan': true}), containsPair('ok', true));
    expect(engine.load(), containsPair('no_scan', false));

    // A theme is kept by name; following the system is kept as nothing.
    expect(engine.prefer({'theme': 'tokyo-night'}), containsPair('ok', true));
    expect(engine.load(), containsPair('theme', 'tokyo-night'));
    expect(engine.prefer({'theme': 'Not A Name'}), contains('error'));
    expect(engine.prefer({'theme': 'system'}), containsPair('ok', true));
    expect(engine.load(), containsPair('theme', ''));
    // A backup is written where chosen, and restored.
    final folder = '${Platform.environment['SHACKLINE_DATA_DIR']}${Platform.pathSeparator}chosen';
    expect(engine.backup({'cmd': 'folder', 'path': 'not a whole path'}), contains('error'));
    expect(engine.backup({'cmd': 'folder', 'path': folder}), containsPair('usual', false));
    expect(engine.prefer({'theme': 'nord'}), containsPair('ok', true));
    final written = engine.backup({'cmd': 'now'})['written'] as String;
    expect(File(written).readAsStringSync().toLowerCase(), isNot(contains('password')));
    expect(engine.prefer({'theme': 'dracula'}), containsPair('ok', true));
    expect(engine.backup({'cmd': 'look', 'path': written})['found'], containsPair('forgets', null));
    expect(engine.backup({'cmd': 'restore', 'path': written}), containsPair('usual', false));
    expect(engine.load(), containsPair('theme', 'nord'));
    expect(engine.backup({'cmd': 'status'})['backups'], isNotEmpty);
    expect(engine.backup({'cmd': 'restore', 'path': '$folder${Platform.pathSeparator}none.json'}), contains('error'));
    expect(engine.backup({'cmd': 'folder', 'path': ''}), containsPair('usual', true));
    expect(engine.prefer({'theme': 'system'}), containsPair('ok', true));

    expect(engine.voice({'cmd': 'status'}), containsPair('busy', null));
    expect(engine.recordings({'cmd': 'status'}), containsPair('playing', null));
    expect(engine.cast({'cmd': 'status'}), containsPair('state', 'off'));
    expect(engine.directory({'cmd': 'status'}), containsPair('count', 0));
    expect(engine.directory({'cmd': 'lookup', 'ids': [1234567]}), containsPair('stations', isEmpty));
  }, skip: skip);
}
