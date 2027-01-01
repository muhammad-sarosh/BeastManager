#pragma once
#include <QtSvg/QSvgRenderer>
#include <QtWidgets/QtWidgets>
#include <random>
#include <sstream>
QPixmap glyph(QString key, int size = 20) {
    static QHash<QPair<QString, int>, QPixmap> cache;
    QPair<QString, int> cacheKey{key, size};
    auto it = cache.constFind(cacheKey);
    if (it != cache.constEnd())
        return *it;
    static const QHash<QString, QString> paths = {
        {"Library", R"(<path d="M3 4h4v16H3z M10 4v16 M14 5l4-1 4 15-4 1z"/>)"},
        {"Profiles",
         R"(<circle cx="9" cy="8" r="3.5"/><path d="M2 20v-1q0-5 7-5t7 5v1 M16 5q6 3 0 6 M18 14q4 1 4 6"/>)"},
        {"Settings",
         R"(<path d="M3 6h6m4 0h8M3 12h11m4 0h3M3 18h3m4 0h11"/><circle cx="11" cy="6" r="2"/><circle cx="16" cy="12" r="2"/><circle cx="8" cy="18" r="2"/>)"},
        {"down", R"(<path d="M6 9l6 6 6-6"/>)"},
        {"layers", R"(<path d="M3 7l9-5 9 5-9 5z M3 12l9 5 9-5 M3 17l9 5 9-5"/>)"},
        {"mod", R"(<path d="M3 7l9-5 9 5v10l-9 5-9-5z M3 7l9 5 9-5 M12 12v10"/>)"}};
    auto svg =
        QString(
            R"(<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg" fill="none" stroke="#decde9" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">%1</svg>)")
            .arg(paths.value(key, paths["mod"]));
    QPixmap pix(size * 2, size * 2);
    pix.fill(Qt::transparent);
    QPainter painter(&pix);
    QSvgRenderer(svg.toUtf8()).render(&painter);
    painter.end();
    pix.setDevicePixelRatio(2);
    cache.insert(cacheKey, pix);
    return pix;
}
class ProfileButton : public QPushButton {
    void paintEvent(QPaintEvent *e) override {
        QPushButton::paintEvent(e);
        QPainter p(this);
        p.setPen(QColor("#f6f2fa"));
        p.drawText(rect().adjusted(14, 0, -36, 0), Qt::AlignLeft | Qt::AlignVCenter,
                   fontMetrics().elidedText(accessibleName(), Qt::ElideRight, 134));
        p.drawPixmap(width() - 30, (height() - 16) / 2, glyph("down", 16));
    }
};
// Preserve the seed-25 sequence used by the original painter. randrange
// samples the high bits and rejects out-of-range values.
class SkyRandom {
    std::mt19937 gen;

  public:
    SkyRandom() {
        // MT19937 init_by_array with one key, 25.
        quint32 a[624];
        a[0] = 19650218;
        for (unsigned i = 1; i < 624; i++)
            a[i] = 1812433253u * (a[i - 1] ^ (a[i - 1] >> 30)) + i;
        int i = 1;
        for (int k = 0; k < 1247; k++) {
            a[i] = (a[i] ^ ((a[i - 1] ^ (a[i - 1] >> 30)) * (k < 624 ? 1664525u : 1566083941u))) +
                   (k < 624 ? 25 : -i);
            if (++i == 624) {
                a[0] = a[623];
                i = 1;
            }
        }
        a[0] = 0x80000000u;
        std::stringstream state;
        for (auto v : a)
            state << v << ' ';
        state << 624;
        state >> gen;
    }
    int range(int start, int stop) {
        int n = stop - start, bits = 0, v;
        for (int t = n; t; t >>= 1)
            bits++;
        do {
            v = gen() >> (32 - bits);
        } while (v >= n);
        return v + start;
    }
};
class Banner : public QFrame {
    void paintEvent(QPaintEvent *) override {
        int w = width(), h = height();
        qreal dpr = devicePixelRatioF();
        static QHash<QPair<QPair<int, int>, int>, QPixmap> cache;
        QPair<QPair<int, int>, int> key{{w, h}, int(dpr * 100 + 0.5)};
        auto it = cache.constFind(key);
        if (it == cache.constEnd()) {
            QPixmap pix(int(w * dpr + 0.5), int(h * dpr + 0.5));
            pix.setDevicePixelRatio(dpr);
            pix.fill(QColor("#131219"));
            QPainter p(&pix);
            p.setRenderHint(QPainter::Antialiasing);
            QLinearGradient g(0, 0, w, h);
            g.setColorAt(0, QColor("#342642"));
            g.setColorAt(.53, QColor("#673859"));
            g.setColorAt(.8, QColor("#ca6472"));
            g.setColorAt(1, QColor("#754064"));
            p.setPen(Qt::NoPen);
            p.setBrush(g);
            QPainterPath clip;
            clip.addRoundedRect(QRectF(rect()), 14, 14);
            p.setClipPath(clip);
            p.drawRect(rect());
            SkyRandom rng;
            p.setBrush(QColor("#ffdbac"));
            for (int i = 0; i < 65; i++) {
                int x = rng.range(18, w - 16);
                p.drawEllipse(QPoint(x, rng.range(8, h - 12)), 1, 1);
            }
            for (auto [r, c] : std::initializer_list<std::pair<int, const char *>>{
                     {84, "#20ffd394"}, {68, "#33ffcc86"}, {55, "#ffca81"}}) {
                p.setBrush(QColor(c));
                p.drawEllipse(QPoint(int(w * .79), 86), r, r);
            }
            int j = 0;
            for (auto col : {"#994959", "#653453", "#422941", "#291e35"}) {
                p.setBrush(QColor(col));
                QPolygon pts;
                pts << QPoint(0, h);
                for (int i = 0; i < 33; i++) {
                    int y = 90 + j * 23 + rng.range(-28, 23) + int(22 * (1 - std::abs(i - 24) / 8.));
                    pts << QPoint(w * i / 32, std::min(h, y + std::max(0, 17 - i) * 7));
                }
                pts << QPoint(w, h);
                p.drawPolygon(pts);
                j++;
            }
            p.end();
            it = cache.insert(key, pix);
        }
        QPainter out(this);
        out.drawPixmap(0, 0, *it);
    }
};
