/// The look of the app: a plain, dense operator console.
library;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'themes.dart';

export 'themes.dart';

/// Capital letters as a callsign is typed, wherever the computer's keyboard is.
class UpperCaseFormatter extends TextInputFormatter {
  const UpperCaseFormatter();

  @override
  TextEditingValue formatEditUpdate(TextEditingValue old, TextEditingValue next) {
    final upper = next.text.toUpperCase();
    return upper == next.text ? next : next.copyWith(text: upper);
  }
}

/// What a callsign box accepts: letters, digits, / and -, in capitals, up to 12.
List<TextInputFormatter> callsignFormatters() => [
      FilteringTextInputFormatter.allow(RegExp(r'[A-Za-z0-9/-]')),
      const UpperCaseFormatter(),
      LengthLimitingTextInputFormatter(12),
    ];

/// Shackline's own colours, the same in every theme: its mark, and the lamps on
/// the top bar.
abstract final class Brand {
  static const blue = Color(0xff1b5796);
  static const white = Color(0xffffffff);
  static const green = Color(0xff5fd08a);
  static const orange = Color(0xfff0a43c);
  static const ink = Color(0xff17212b);
}

extension Colours on BuildContext {
  /// The colours of the theme in use.
  Palette get colours => Theme.of(this).extension<Palette>() ?? lightPalette;
}

/// For station and talkgroup numbers, times and the log.
const mono = TextStyle(fontFamily: 'Consolas', fontFamilyFallback: ['Menlo', 'monospace']);

const _face = 'Segoe UI';
const _corner = RoundedRectangleBorder(borderRadius: BorderRadius.all(Radius.circular(3)));
const _size = Size(64, 44);
const _label = TextStyle(fontFamily: _face, fontSize: 14, fontWeight: FontWeight.w600);

final _themes = <Palette, ThemeData>{};

/// Material's widgets, dressed in a palette. Made once for each.
ThemeData consoleTheme(Palette p) => _themes.putIfAbsent(p, () => _build(p));

ThemeData _build(Palette p) {
  final colours = ColorScheme.fromSeed(seedColor: p.accent, brightness: p.brightness).copyWith(
    primary: p.accent,
    onPrimary: p.page,
    primaryContainer: p.accentWash,
    onPrimaryContainer: p.text,
    secondary: p.accent,
    onSecondary: p.page,
    secondaryContainer: p.accentWash,
    onSecondaryContainer: p.text,
    surface: p.page,
    onSurface: p.text,
    onSurfaceVariant: p.soft,
    surfaceContainerLowest: p.page,
    surfaceContainerLow: p.page,
    surfaceContainer: p.side,
    surfaceContainerHigh: p.side,
    surfaceContainerHighest: p.rule,
    surfaceTint: Colors.transparent,
    outline: p.edge,
    outlineVariant: p.rule,
    error: p.red,
    onError: p.page,
    errorContainer: p.redWash,
    onErrorContainer: p.text,
    inverseSurface: p.text,
    onInverseSurface: p.page,
  );
  return ThemeData(
    colorScheme: colours,
    extensions: [p],
    fontFamily: _face,
    scaffoldBackgroundColor: p.page,
    canvasColor: p.page,
    dialogTheme: DialogThemeData(
      backgroundColor: p.page,
      shape: RoundedRectangleBorder(side: BorderSide(color: p.rule), borderRadius: const BorderRadius.all(Radius.circular(4))),
    ),
    filledButtonTheme: FilledButtonThemeData(style: FilledButton.styleFrom(shape: _corner, minimumSize: _size, textStyle: _label)),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(shape: _corner, minimumSize: _size, textStyle: _label, foregroundColor: p.text, disabledForegroundColor: p.edge, side: BorderSide(color: p.edge)),
    ),
    textButtonTheme: TextButtonThemeData(style: TextButton.styleFrom(shape: _corner, minimumSize: _size, textStyle: _label)),
  );
}

/// A text field's frame.
InputDecoration boxed(BuildContext context, String label, {String? helper}) {
  final p = context.colours;
  return InputDecoration(
    labelText: label,
    helperText: helper,
    isDense: true,
    filled: true,
    fillColor: p.page,
    border: const OutlineInputBorder(borderRadius: BorderRadius.all(Radius.circular(3))),
    enabledBorder: OutlineInputBorder(borderRadius: const BorderRadius.all(Radius.circular(3)), borderSide: BorderSide(color: p.edge)),
  );
}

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
    canvas.drawRRect(RRect.fromRectAndRadius(Offset.zero & size, Radius.circular(s * 0.22)), Paint()..color = Brand.blue);
    final line = Paint()
      ..color = Brand.white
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
      canvas.drawLine(Offset(s * x, s * (0.66 - half)), Offset(s * x, s * (0.66 + half)), line..color = Brand.orange);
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
      color: context.colours.bar,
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
                if (!narrow || id == null) Text('Shackline', style: TextStyle(color: context.colours.onBar, fontSize: 18, fontWeight: FontWeight.w700)),
                const SizedBox(width: 18),
                Expanded(
                  child: Text.rich(
                    TextSpan(children: [
                      if (id != null && callsign.isNotEmpty) TextSpan(text: '$callsign   ', style: TextStyle(color: context.colours.onBar, fontWeight: FontWeight.w700)),
                      if (id != null) TextSpan(text: '$id'),
                    ]),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: mono.copyWith(color: context.colours.barSoft, fontSize: 15),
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
