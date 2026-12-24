// Tool animations: the opening scene, a wrench loader for waits and a short
// "saved" burst. All of them step aside when the phone asks for less motion.

import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

/// Plays the opening scene once (about 2.6 s), then [child] (sign-in) rises
/// in. A tap skips to it.
class ToolSplash extends StatefulWidget {
  const ToolSplash({super.key, required this.child, required this.title});
  final Widget child;
  final String title;

  @override
  State<ToolSplash> createState() => _ToolSplashState();
}

class _ToolSplashState extends State<ToolSplash>
    with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 2600),
  );
  bool _done = false;
  bool _calm = false;

  @override
  void initState() {
    super.initState();
    _c.addStatusListener((s) {
      if (s == AnimationStatus.completed && mounted) {
        setState(() => _done = true);
      }
    });
    _c.forward();
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (MediaQuery.maybeDisableAnimationsOf(context) ?? false) {
      _done = true;
      _calm = true;
    }
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    // After the tools, the app (sign-in) rises in.
    if (_done) {
      return TweenAnimationBuilder<double>(
        tween: Tween(begin: 0, end: 1),
        duration: _calm ? Duration.zero : const Duration(milliseconds: 550),
        curve: Curves.easeOutCubic,
        builder: (context, v, child) => Opacity(
          opacity: v,
          child: Transform.translate(
            offset: Offset(0, 28 * (1 - v)),
            child: child,
          ),
        ),
        child: widget.child,
      );
    }
    return Stack(
      children: [
        // Built already (so it is ready), shown once the tools are done.
        Opacity(opacity: 0, child: IgnorePointer(child: widget.child)),
        Positioned.fill(
          child: GestureDetector(
            onTap: () => setState(() => _done = true),
            child: AnimatedBuilder(
              animation: _c,
              builder: (context, _) {
                final t = _c.value;
                final fade =
                    1 -
                    Curves.easeIn.transform(((t - 0.85) / 0.15).clamp(0, 1));
                return Opacity(
                  opacity: fade,
                  child: Container(
                    decoration: const BoxDecoration(
                      gradient: RadialGradient(
                        center: Alignment(0, -0.2),
                        radius: 1.1,
                        colors: [Color(0xFF1D3B34), Color(0xFF0A0F0E)],
                      ),
                    ),
                    alignment: Alignment.center,
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        SizedBox(
                          width: 300,
                          height: 140,
                          child: CustomPaint(painter: _SplashPainter(t)),
                        ),
                        const SizedBox(height: 12),
                        Opacity(
                          opacity: ((t - 0.45) / 0.2).clamp(0, 1),
                          child: Text(
                            widget.title,
                            textAlign: TextAlign.center,
                            style: const TextStyle(
                              color: Colors.white,
                              fontSize: 26,
                              fontWeight: FontWeight.w800,
                              decoration: TextDecoration.none,
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),
                );
              },
            ),
          ),
        ),
      ],
    );
  }
}

const _teal = Color(0xFF3FA58A);
const _gold = Color(0xFFF0B429);
const _steel = Color(0xFFB9C2C8);

double _seg(double t, double a, double b) =>
    ((t - a) / (b - a)).clamp(0.0, 1.0);

/// Wrench tightens a bolt, hammer drives a nail, screwdriver turns a screw.
class _SplashPainter extends CustomPainter {
  _SplashPainter(this.t);
  final double t;

  @override
  void paint(Canvas canvas, Size size) {
    final fill = Paint()..style = PaintingStyle.fill;
    // --- bolt + wrench (left)
    canvas.save();
    canvas.translate(size.width * 0.18, size.height * 0.45);
    final turn = Curves.easeInOut.transform(_seg(t, 0.05, 0.6));
    canvas.save();
    canvas.rotate(turn * math.pi / 2);
    _hex(canvas, 13, fill..color = _steel);
    canvas.restore();
    canvas.save();
    canvas.rotate(-1.1 + turn * 1.8);
    final ring = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 7
      ..color = _teal;
    canvas.drawArc(
      Rect.fromCircle(center: Offset.zero, radius: 19),
      0.5,
      5.3,
      false,
      ring,
    );
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        const Rect.fromLTWH(-5, 17, 10, 50),
        const Radius.circular(5),
      ),
      fill..color = _teal,
    );
    canvas.restore();
    canvas.restore();

    // --- board, nail, hammer (middle)
    canvas.save();
    canvas.translate(size.width * 0.5, size.height * 0.72);
    final hit = _seg(t, 0.3, 0.55);
    final strike = hit < 0.7 ? Curves.easeIn.transform(hit / 0.7) : 1.0;
    final nailDown = strike >= 1 ? 10.0 : 0.0;
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        const Rect.fromLTWH(-34, 6, 68, 12),
        const Radius.circular(3),
      ),
      fill..color = const Color(0xFF8A5A26),
    );
    canvas.drawRect(
      Rect.fromLTWH(-2, -28 + nailDown, 4, 34 - nailDown),
      fill..color = const Color(0xFFC7CDD3),
    );
    canvas.drawRect(Rect.fromLTWH(-6, -31 + nailDown, 12, 4), fill);
    // hammer swings down around its grip end
    canvas.save();
    canvas.translate(64, -38 + nailDown);
    canvas.rotate((1 - strike) * 0.7);
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        const Rect.fromLTWH(-64, -4, 64, 8),
        const Radius.circular(4),
      ),
      fill..color = _gold,
    );
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        const Rect.fromLTWH(-78, -12, 26, 20),
        const Radius.circular(4),
      ),
      fill..color = _teal,
    );
    canvas.restore();
    if (hit > 0.65 && hit < 1) {
      final k = (hit - 0.65) / 0.35;
      canvas.drawCircle(
        Offset(0, -32 + nailDown),
        6 + 14 * k,
        Paint()..color = const Color(0xFFFFE08A).withValues(alpha: 1 - k),
      );
    }
    canvas.restore();

    // --- screw + screwdriver (right)
    canvas.save();
    canvas.translate(size.width * 0.82, size.height * 0.55);
    final drive = Curves.easeOut.transform(_seg(t, 0.4, 0.85));
    canvas.save();
    canvas.rotate(drive * math.pi * 3);
    canvas.drawCircle(Offset.zero, 12, fill..color = _steel);
    canvas.drawRect(
      const Rect.fromLTWH(-9, -2, 18, 4),
      fill..color = const Color(0xFF0F1716),
    );
    canvas.restore();
    final drop = (1 - Curves.easeOut.transform(_seg(t, 0.35, 0.5))) * -30;
    canvas.drawRect(
      Rect.fromLTWH(-2.5, -50 + drop, 5, 36),
      fill..color = _teal,
    );
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Rect.fromLTWH(-8, -82 + drop, 16, 32),
        const Radius.circular(7),
      ),
      fill..color = _gold,
    );
    canvas.restore();
  }

  void _hex(Canvas canvas, double r, Paint paint) {
    final path = Path();
    for (var i = 0; i < 6; i++) {
      final a = math.pi / 6 + i * math.pi / 3;
      final p = Offset(r * math.cos(a), r * math.sin(a));
      if (i == 0) {
        path.moveTo(p.dx, p.dy);
      } else {
        path.lineTo(p.dx, p.dy);
      }
    }
    canvas.drawPath(path..close(), paint);
  }

  @override
  bool shouldRepaint(_SplashPainter old) => old.t != t;
}

/// A wrench turning a nut, for waits.
class ToolLoader extends StatefulWidget {
  const ToolLoader({super.key, this.size = 44, this.label});
  final double size;
  final String? label;

  @override
  State<ToolLoader> createState() => _ToolLoaderState();
}

class _ToolLoaderState extends State<ToolLoader>
    with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 1200),
  );

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (MediaQuery.maybeDisableAnimationsOf(context) ?? false) {
      _c.stop();
    } else if (!_c.isAnimating) {
      _c.repeat();
    }
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final color = Theme.of(context).colorScheme.primary;
    final nut = Theme.of(context).colorScheme.outline;
    return Semantics(
      label: widget.label ?? 'Loading',
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          SizedBox.square(
            dimension: widget.size,
            child: AnimatedBuilder(
              animation: _c,
              builder: (context, _) => CustomPaint(
                painter: _LoaderPainter(
                  Curves.easeInOutCubic.transform((_c.value / 0.6).clamp(0, 1)),
                  color,
                  nut,
                ),
              ),
            ),
          ),
          if (widget.label != null) ...[
            const SizedBox(height: 8),
            Text(widget.label!),
          ],
        ],
      ),
    );
  }
}

class _LoaderPainter extends CustomPainter {
  _LoaderPainter(this.k, this.color, this.nut);
  final double k;
  final Color color;
  final Color nut;

  @override
  void paint(Canvas canvas, Size size) {
    final s = size.width / 48;
    canvas.translate(size.width / 2, size.height / 2);
    canvas.scale(s);
    canvas.rotate(k * math.pi);
    final path = Path();
    for (var i = 0; i < 6; i++) {
      final a = math.pi / 6 + i * math.pi / 3;
      final p = Offset(7 * math.cos(a), 7 * math.sin(a));
      i == 0 ? path.moveTo(p.dx, p.dy) : path.lineTo(p.dx, p.dy);
    }
    canvas.drawPath(path..close(), Paint()..color = nut);
    canvas.drawArc(
      Rect.fromCircle(center: Offset.zero, radius: 11),
      0.5,
      5.2,
      false,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 4
        ..color = color,
    );
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        const Rect.fromLTWH(10, -3, 13, 6),
        const Radius.circular(3),
      ),
      Paint()..color = color,
    );
  }

  @override
  bool shouldRepaint(_LoaderPainter old) => old.k != k || old.color != color;
}

/// A big tick that pops up for a moment: "saved". Returns when it is gone.
Future<void> showSavedBurst(BuildContext context, String text) async {
  final overlay = Overlay.maybeOf(context);
  if (overlay == null) return;
  final reduce = MediaQuery.maybeDisableAnimationsOf(context) ?? false;
  final entry = OverlayEntry(
    builder: (_) => IgnorePointer(
      child: Center(
        child: TweenAnimationBuilder<double>(
          tween: Tween(begin: 0, end: 1),
          duration: reduce ? Duration.zero : const Duration(milliseconds: 420),
          curve: Curves.elasticOut,
          builder: (context, v, child) =>
              Transform.scale(scale: 0.6 + 0.4 * v, child: child),
          child: Material(
            color: Colors.transparent,
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 26, vertical: 20),
              decoration: BoxDecoration(
                color: const Color(0xEE0F1716),
                borderRadius: BorderRadius.circular(20),
              ),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  const Icon(Icons.check_circle, color: _teal, size: 64),
                  const SizedBox(height: 8),
                  Text(
                    text,
                    textAlign: TextAlign.center,
                    style: const TextStyle(
                      color: Colors.white,
                      fontSize: 18,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    ),
  );
  overlay.insert(entry);
  await Future<void>.delayed(const Duration(milliseconds: 1100));
  entry.remove();
}
