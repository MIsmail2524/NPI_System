// Tool animations: the opening scene, a wrench loader for waits and a short
// "saved" burst. All of them step aside when the phone asks for less motion.

import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

/// Plays the measuring-tape loading scene once (about 2.6 s), then [child]
/// (sign-in) rises in. A tap skips to it.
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
        // Built already (so it is ready), shown once the scene is done.
        Opacity(opacity: 0, child: IgnorePointer(child: widget.child)),
        Positioned.fill(
          child: GestureDetector(
            onTap: () => setState(() => _done = true),
            child: AnimatedBuilder(
              animation: _c,
              builder: (context, _) => Semantics(
                label: '${widget.title} is loading',
                // The scene fades away at the end; sign-in rises in after.
                child: Opacity(
                  opacity: 1 - _seg(_c.value, 0.9, 1),
                  child: CustomPaint(painter: _TapePainter(_c.value)),
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }
}

const _teal = Color(0xFF3FA58A);

double _seg(double t, double a, double b) =>
    ((t - a) / (b - a)).clamp(0.0, 1.0);

/// Loading scene: a close-up of a measuring tape (slow push-in, blade
/// markings sliding out, a glint), then the camera flies into the hole in its
/// centre until the screen is dark, and sign-in rises in.
class _TapePainter extends CustomPainter {
  _TapePainter(this.t);
  final double t;

  @override
  void paint(Canvas canvas, Size size) {
    final bg = Paint()
      ..shader = const RadialGradient(
        colors: [Color(0xFF22302D), Color(0xFF0D1312)],
      ).createShader(Offset.zero & size);
    canvas.drawRect(Offset.zero & size, bg);

    // Camera: push-in for the first 40 %, then an accelerating fly-through.
    final push = Curves.easeOutCubic.transform(_seg(t, 0, 0.4));
    final fly = Curves.easeInQuart.transform(_seg(t, 0.42, 0.86));
    // The whole tool (case and blade, about 480 units wide) fits the screen.
    final unit = math.min(size.width / 500, size.height / 560);
    final scale = unit * (1.15 - 0.15 * push) * math.pow(40, fly);
    final c = Offset(size.width / 2, size.height * 0.46);
    canvas.save();
    canvas.translate(c.dx, c.dy);
    canvas.scale(scale.toDouble());
    // Frame the whole tool first, then centre on the hole (the origin) and
    // fly straight into it.
    canvas.translate(
      -80 * (1 - Curves.easeInOut.transform(_seg(t, 0.3, 0.6))),
      0,
    );
    _drawTape(canvas, push);
    canvas.restore();

    // Inside the tape it goes dark, then the app appears.
    final dark = _seg(t, 0.8, 0.9);
    if (dark > 0) {
      canvas.drawRect(
        Offset.zero & size,
        Paint()..color = const Color(0xFF070A0A).withValues(alpha: dark),
      );
    }
    final cap = (_seg(t, 0.05, 0.2) * (1 - _seg(t, 0.4, 0.55)));
    if (cap > 0) {
      final tp = TextPainter(
        text: TextSpan(
          text: 'Measuring up your shop…',
          style: TextStyle(
            color: const Color(0xFFB9C9C4).withValues(alpha: cap),
            fontSize: 15,
            fontWeight: FontWeight.w600,
          ),
        ),
        textDirection: TextDirection.ltr,
      )..layout();
      tp.paint(canvas, Offset((size.width - tp.width) / 2, size.height * 0.86));
    }
  }

  void _drawTape(Canvas canvas, double push) {
    final p = Paint();
    // shadow
    canvas.drawOval(
      Rect.fromCenter(center: const Offset(0, 180), width: 300, height: 30),
      Paint()
        ..color = const Color(0x66000000)
        ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 10),
    );
    // blade with markings, coming out of the mouth on the right
    canvas.save();
    canvas.clipRect(const Rect.fromLTWH(140, 70, 400, 34));
    canvas.drawRect(
      const Rect.fromLTWH(140, 72, 400, 30),
      p..color = const Color(0xFFF7E07A),
    );
    final slide = 150 * _seg(t, 0.05, 0.6);
    final ticks = Paint()..color = const Color(0xFF1D1D1B);
    for (var i = 0; i < 60; i++) {
      final x = 140 + i * 10 + slide - 150;
      if (x < 140) continue;
      final big = i % 5 == 0;
      canvas.drawRect(
        Rect.fromLTWH(x, 72, big ? 2.4 : 1.4, big ? 13 : 8),
        ticks,
      );
    }
    canvas.restore();
    canvas.drawRect(
      const Rect.fromLTWH(300, 64, 12, 46),
      p..color = const Color(0xFF2A2F31),
    );
    // case
    final body = RRect.fromRectAndRadius(
      Rect.fromCenter(center: Offset.zero, width: 300, height: 290),
      const Radius.circular(56),
    );
    canvas.drawRRect(
      body,
      Paint()
        ..shader = const LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          colors: [Color(0xFFFFD25A), Color(0xFFF0B429), Color(0xFFB87D12)],
        ).createShader(body.outerRect),
    );
    canvas.save();
    canvas.clipRRect(body);
    canvas.drawRect(
      const Rect.fromLTWH(-150, 50, 300, 95),
      p..color = const Color(0xE61F2426),
    );
    // glint sweeping across the case
    final gx = -260 + 520 * _seg(t, 0.08, 0.45);
    canvas.drawRect(
      Rect.fromLTWH(gx, -160, 90, 320),
      Paint()
        ..shader = const LinearGradient(
          colors: [Color(0x00FFFFFF), Color(0x66FFFFFF), Color(0x00FFFFFF)],
        ).createShader(Rect.fromLTWH(gx, -160, 90, 320)),
    );
    canvas.restore();
    canvas.drawRRect(
      body,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 3
        ..color = const Color(0xFF7A520A),
    );
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        const Rect.fromLTWH(130, 50, 36, 70),
        const Radius.circular(10),
      ),
      p..color = const Color(0xFF111111),
    );
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        const Rect.fromLTWH(-100, -164, 80, 34),
        const Radius.circular(10),
      ),
      p..color = const Color(0xFFC8372D),
    );
    // face, label, hole
    canvas.drawCircle(
      Offset.zero,
      104,
      Paint()
        ..shader = const RadialGradient(
          center: Alignment(-0.16, -0.24),
          colors: [Color(0xFF3A4246), Color(0xFF14191B)],
        ).createShader(Rect.fromCircle(center: Offset.zero, radius: 104)),
    );
    canvas.drawCircle(
      Offset.zero,
      104,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 6
        ..color = const Color(0xFFC9CED2),
    );
    final label = TextPainter(
      text: const TextSpan(
        text: 'RetailOS',
        style: TextStyle(
          color: Color(0xFFF2F2EF),
          fontSize: 28,
          fontWeight: FontWeight.w800,
        ),
      ),
      textDirection: TextDirection.ltr,
    )..layout();
    label.paint(canvas, Offset(-label.width / 2, -62));
    final sizeText = TextPainter(
      text: const TextSpan(
        text: '5m / 16ft',
        style: TextStyle(
          color: Color(0xFFB9C2C8),
          fontSize: 14,
          fontWeight: FontWeight.w600,
        ),
      ),
      textDirection: TextDirection.ltr,
    )..layout();
    sizeText.paint(canvas, Offset(-sizeText.width / 2, 36));
    canvas.drawCircle(Offset.zero, 26, p..color = const Color(0xFF070A0A));
    canvas.drawCircle(
      Offset.zero,
      26,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 4
        ..color = const Color(0xFF5D676C),
    );
  }

  @override
  bool shouldRepaint(_TapePainter old) => old.t != t;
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
