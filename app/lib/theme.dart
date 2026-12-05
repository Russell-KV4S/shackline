/// The look of the app: a plain, dense operator console.
library;

import 'package:material_ui/material_ui.dart';

abstract final class Palette {
  static const text = Color(0xff17212b);
  static const soft = Color(0xff47586a);
  static const onDark = Color(0xffc3ced9);
  static const page = Color(0xffffffff);
  static const side = Color(0xffeef1f4);
  static const rule = Color(0xffd9e0e6);
  static const edge = Color(0xff8797a6);
  static const blue = Color(0xff1b5796);
  static const blueWash = Color(0xffe3eefa);
  static const red = Color(0xffb3331f);
  static const redWash = Color(0xfffbe7e3);
  static const amber = Color(0xff8a5300);
  static const amberWash = Color(0xfffff0d1);
  static const green = Color(0xff5fd08a);
  static const orange = Color(0xfff0a43c);
}

/// For station and talkgroup numbers, times and the log.
const mono = TextStyle(fontFamily: 'Consolas', fontFamilyFallback: ['Menlo', 'monospace']);

const _face = 'Segoe UI';
const _corner = RoundedRectangleBorder(borderRadius: BorderRadius.all(Radius.circular(3)));
const _size = Size(64, 44);
const _label = TextStyle(fontFamily: _face, fontSize: 14, fontWeight: FontWeight.w600);

ThemeData consoleTheme() {
  final colours = ColorScheme.fromSeed(seedColor: Palette.blue).copyWith(
    primary: Palette.blue,
    onPrimary: Palette.page,
    surface: Palette.page,
    onSurface: Palette.text,
    onSurfaceVariant: Palette.soft,
    outline: Palette.edge,
    outlineVariant: Palette.rule,
    error: Palette.red,
    onError: Palette.page,
  );
  return ThemeData(
    colorScheme: colours,
    fontFamily: _face,
    scaffoldBackgroundColor: Palette.page,
    dialogTheme: const DialogThemeData(backgroundColor: Palette.page, shape: RoundedRectangleBorder(borderRadius: BorderRadius.all(Radius.circular(4)))),
    filledButtonTheme: FilledButtonThemeData(style: FilledButton.styleFrom(shape: _corner, minimumSize: _size, textStyle: _label)),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(shape: _corner, minimumSize: _size, textStyle: _label, foregroundColor: Palette.text, disabledForegroundColor: Palette.edge, side: const BorderSide(color: Palette.edge)),
    ),
    textButtonTheme: TextButtonThemeData(style: TextButton.styleFrom(shape: _corner, minimumSize: _size, textStyle: _label)),
  );
}

/// A text field's frame.
InputDecoration boxed(String label, {String? helper}) => InputDecoration(
      labelText: label,
      helperText: helper,
      isDense: true,
      filled: true,
      fillColor: Palette.page,
      border: const OutlineInputBorder(borderRadius: BorderRadius.all(Radius.circular(3))),
      enabledBorder: const OutlineInputBorder(borderRadius: BorderRadius.all(Radius.circular(3)), borderSide: BorderSide(color: Palette.edge)),
    );

/// Shackline's own mark: a shack roof over three bars of speech. The same shape
/// is drawn into the program's icon by `tools/make-icon.py`.
class Mark extends StatelessWidget {
  const Mark({super.key, this.size = 28});

  final double size;

  @override
  Widget build(BuildContext context) => CustomPaint(size: Size.square(size), painter: const _MarkPainter());
}

class _MarkPainter extends CustomPainter {
  const _MarkPainter();

  @override
  void paint(Canvas canvas, Size size) {
    final s = size.width;
    canvas.drawRRect(RRect.fromRectAndRadius(Offset.zero & size, Radius.circular(s * 0.22)), Paint()..color = Palette.blue);
    final line = Paint()
      ..color = Palette.page
      ..style = PaintingStyle.stroke
      ..strokeWidth = s * 0.09
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    canvas.drawPath(
      Path()
        ..moveTo(s * 0.18, s * 0.45)
        ..lineTo(s * 0.50, s * 0.19)
        ..lineTo(s * 0.82, s * 0.45),
      line,
    );
    for (final (x, half) in const [(0.32, 0.07), (0.50, 0.15), (0.68, 0.07)]) {
      canvas.drawLine(Offset(s * x, s * (0.66 - half)), Offset(s * x, s * (0.66 + half)), line..color = Palette.orange);
    }
  }

  @override
  bool shouldRepaint(_MarkPainter old) => false;
}

/// The dark bar across the top of every screen.
class TopBar extends StatelessWidget implements PreferredSizeWidget {
  const TopBar({super.key, this.id, this.callsign = '', this.leading, this.trailing = const []});

  /// The DMR ID logged in with.
  final int? id;
  final String callsign;
  final Widget? leading;
  final List<Widget> trailing;

  @override
  Size get preferredSize => const Size.fromHeight(52);

  @override
  Widget build(BuildContext context) {
    final narrow = MediaQuery.sizeOf(context).width < 520;
    return Material(
      color: Palette.text,
      child: SafeArea(
        bottom: false,
        child: SizedBox(
          height: 52,
          child: Padding(
            padding: EdgeInsets.only(left: leading == null ? 16 : 4, right: 8),
            child: Row(
              children: [
                if (leading != null) ...[leading!, const SizedBox(width: 4)],
                const Mark(),
                const SizedBox(width: 10),
                if (!narrow || id == null) const Text('Shackline', style: TextStyle(color: Palette.page, fontSize: 18, fontWeight: FontWeight.w700)),
                const SizedBox(width: 18),
                Expanded(
                  child: Text.rich(
                    TextSpan(children: [
                      if (id != null && callsign.isNotEmpty) TextSpan(text: '$callsign   ', style: const TextStyle(color: Palette.page, fontWeight: FontWeight.w700)),
                      if (id != null) TextSpan(text: '$id'),
                    ]),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: mono.copyWith(color: Palette.onDark, fontSize: 15),
                  ),
                ),
                ...trailing,
              ],
            ),
          ),
        ),
      ),
    );
  }
}
