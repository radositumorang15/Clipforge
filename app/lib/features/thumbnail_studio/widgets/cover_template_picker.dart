import 'package:flutter/material.dart';

import '../models/cover_template_models.dart';
import 'cover_template_canvas.dart';

class CoverTemplatePickerGrid extends StatelessWidget {
  const CoverTemplatePickerGrid({
    super.key,
    required this.spec,
    required this.onSelectTemplate,
    required this.isAttachedToIntro,
  });

  final CoverSpec spec;
  final ValueChanged<CoverTemplateId> onSelectTemplate;
  final bool isAttachedToIntro;

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          children: [
            const Text(
              'Template Cover / Intro',
              style: TextStyle(
                color: Colors.white,
                fontSize: 13,
                fontWeight: FontWeight.w700,
              ),
            ),
            const Spacer(),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
              decoration: BoxDecoration(
                color: (isAttachedToIntro
                        ? const Color(0xFF22C55E)
                        : Colors.white)
                    .withValues(alpha: 0.12),
                borderRadius: BorderRadius.circular(20),
              ),
              child: Text(
                isAttachedToIntro ? 'Terpasang di Intro' : 'Belum dipasang',
                style: TextStyle(
                  fontSize: 10.5,
                  fontWeight: FontWeight.w600,
                  color: isAttachedToIntro
                      ? const Color(0xFF4ADE80)
                      : Colors.white60,
                ),
              ),
            ),
          ],
        ),
        const SizedBox(height: 12),
        GridView.builder(
          shrinkWrap: true,
          physics: const NeverScrollableScrollPhysics(),
          itemCount: CoverTemplateId.values.length,
          gridDelegate: const SliverGridDelegateWithFixedCrossAxisCount(
            crossAxisCount: 3,
            crossAxisSpacing: 8,
            mainAxisSpacing: 10,
            childAspectRatio: 0.56,
          ),
          itemBuilder: (context, index) {
            final tpl = CoverTemplateId.values[index];
            final active = spec.template == tpl;
            return InkWell(
              onTap: () => onSelectTemplate(tpl),
              borderRadius: BorderRadius.circular(10),
              child: AnimatedContainer(
                duration: const Duration(milliseconds: 160),
                padding: const EdgeInsets.all(5),
                decoration: BoxDecoration(
                  color: active
                      ? Colors.white.withValues(alpha: 0.08)
                      : const Color(0xFF121318),
                  borderRadius: BorderRadius.circular(10),
                  border: Border.all(
                    color: active
                        ? Colors.white.withValues(alpha: 0.85)
                        : Colors.white.withValues(alpha: 0.07),
                    width: active ? 1.4 : 0.8,
                  ),
                ),
                child: Column(
                  children: [
                    Expanded(
                      child: ClipRRect(
                        borderRadius: BorderRadius.circular(6),
                        child: IgnorePointer(
                          child: CoverTemplateCanvas(
                            interactive: false,
                            spec: spec.copyWith(
                              template: tpl,
                              accentColor: tpl.defaultAccent,
                              transform: CoverTransform.identity,
                            ),
                          ),
                        ),
                      ),
                    ),
                    const SizedBox(height: 6),
                    Text(
                      tpl.label,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 10,
                        fontWeight: active ? FontWeight.w700 : FontWeight.w500,
                        color: active ? Colors.white : Colors.white60,
                      ),
                    ),
                  ],
                ),
              ),
            );
          },
        ),
      ],
    );
  }
}
