import 'package:material_ui/material_ui.dart';

import 'session.dart';
import 'theme.dart';

/// Says that a newer Shackline is out, and offers it. Nothing is shown otherwise,
/// and nothing is installed without being asked.
class UpdateNotice extends StatelessWidget {
  const UpdateNotice(this.session, {super.key});

  final Session session;

  @override
  Widget build(BuildContext context) {
    final u = session.updates;
    if (u.newer == null) return const SizedBox.shrink();
    return Container(
      key: const Key('update-notice'),
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
      decoration: BoxDecoration(color: context.colours.accentWash, border: Border.all(color: context.colours.accent), borderRadius: BorderRadius.circular(4)),
      child: UpdateOffer(session),
    );
  }
}

/// The newer release, and the next thing to do about it.
class UpdateOffer extends StatelessWidget {
  const UpdateOffer(this.session, {super.key});

  final Session session;

  @override
  Widget build(BuildContext context) {
    final u = session.updates;
    final version = u.newer;
    if (version == null) return const SizedBox.shrink();
    final downloading = u.busy == 'downloading';
    final text = !u.installable
        ? 'Shackline $version is out. This copy cannot update itself; get it from ${u.page}'
        : u.ready
            ? session.engaged
                ? 'Shackline $version is ready. Restart when you have finished.'
                : 'Shackline $version is ready.'
            : downloading
                ? 'Downloading Shackline $version…'
                : 'Shackline $version is out. You have ${u.version}.';
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: 8,
      children: [
        Wrap(
          alignment: WrapAlignment.spaceBetween,
          crossAxisAlignment: WrapCrossAlignment.center,
          spacing: 12,
          runSpacing: 8,
          children: [
            SelectableText(text, style: const TextStyle(fontWeight: FontWeight.w600)),
            if (u.installable && u.ready)
              FilledButton(
                style: FilledButton.styleFrom(backgroundColor: context.colours.accent, disabledBackgroundColor: context.colours.rule, disabledForegroundColor: context.colours.soft),
                onPressed: session.engaged ? null : session.restartToUpdate,
                child: const Text('Restart to finish'),
              )
            else if (u.installable && !downloading)
              FilledButton(style: FilledButton.styleFrom(backgroundColor: context.colours.accent), onPressed: session.downloadUpdate, child: const Text('Update')),
          ],
        ),
        if (downloading) LinearProgressIndicator(color: context.colours.accent, backgroundColor: context.colours.rule),
        if (u.problem != null) Text('That did not work: ${u.problem}', style: TextStyle(color: context.colours.red)),
      ],
    );
  }
}
