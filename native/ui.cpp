// Qt Widgets adapter. Application state, validation, network and disk
// operations live in Rust. No Python interpreter is loaded.
#include "art.hpp"
using Obj = QJsonObject;
using Array = QJsonArray;
using Str = QString;
using Action = std::function<void()>;
extern "C" char *request(const char *);
extern "C" void release(char *);
extern "C" int update_progress();
static Str root;
static QLockFile *appLock = nullptr;
static Obj query(Obj q) {
    auto data = QJsonDocument(q).toJson(QJsonDocument::Compact);
    char *raw = request(data.constData());
    auto out = QJsonDocument::fromJson(raw).object();
    release(raw);
    return out;
}
static QJsonValue call(Obj q) {
    auto out = query(q);
    if (out.contains("error"))
        throw out["error"].toString();
    return out["result"];
}
static QLabel *label(Str t, int size = 14, Str color = "#f6f2fa", bool bold = false, bool wrap = false) {
    auto w = new QLabel;
    w->setTextFormat(Qt::PlainText);
    w->setText(t);
    if (size == 14 && !bold && color == "#f6f2fa") {
        // Inherits QWidget default styling without per-widget stylesheet parsing.
    } else if (size == 17 && bold && color == "#f6f2fa") {
        w->setObjectName("l17b");
    } else if (size == 13 && !bold && color == "#b5a9c6") {
        w->setObjectName("l13v");
    } else if (size == 13 && !bold && color == "#c3bbcf") {
        w->setObjectName("l13d");
    } else if (size == 12 && !bold && color == "#ccabdf") {
        w->setObjectName("l12s");
    } else if (size == 12 && !bold && color == "#baaaca") {
        w->setObjectName("l12l");
    } else if (size == 18 && bold && color == "#f6f2fa") {
        w->setObjectName("l18b");
    } else if (size == 15 && bold && color == "#f6f2fa") {
        w->setObjectName("l15b");
    } else if (size == 16 && bold && color == "#f6f2fa") {
        w->setObjectName("l16b");
    } else if (size == 14 && !bold && color == "#c3bbcf") {
        w->setObjectName("l14m");
    } else if (size == 14 && !bold && color == "#d3bfdc") {
        w->setObjectName("l14p");
    } else if (size == 14 && !bold && color == "#bcb1cb") {
        w->setObjectName("l14b");
    } else if (size == 13 && !bold && color == "#bcb1cb") {
        w->setObjectName("l13b");
    } else {
        w->setStyleSheet(
            Str("color:%1;font-size:%2px;font-weight:%3").arg(color).arg(size).arg(bold ? 700 : 400));
    }
    w->setWordWrap(wrap);
    return w;
}
static QPixmap cachedIcon(const Str &path, int target) {
    static QHash<QPair<Str, int>, QPixmap> cache;
    QPair<Str, int> key{path, target};
    auto it = cache.constFind(key);
    if (it != cache.constEnd())
        return *it;
    QPixmap image;
    if (!path.isEmpty() && image.load(path, "PNG") && !image.isNull())
        image = image.scaled(target, target, Qt::KeepAspectRatio, Qt::SmoothTransformation);
    cache.insert(key, image);
    return image;
}
static QVBoxLayout *box(QWidget *w, int x, int y, int gap = 12) {
    auto l = new QVBoxLayout(w);
    l->setContentsMargins(x, y, x, y);
    l->setSpacing(gap);
    return l;
}
static QHBoxLayout *row(QBoxLayout *l, std::initializer_list<QWidget *> items) {
    auto h = new QHBoxLayout;
    h->setSpacing(10);
    for (auto w : items) {
        if (w)
            h->addWidget(w);
        else
            h->addStretch();
    }
    l->addLayout(h);
    return h;
}
static void divider(QBoxLayout *l) {
    auto w = new QFrame;
    w->setObjectName("div");
    w->setFixedHeight(1);
    l->addWidget(w);
}
static QVBoxLayout *scroll(QBoxLayout *parent, int gap = 12, int stretch = 0) {
    auto area = new QScrollArea;
    area->setWidgetResizable(true);
    auto body = new QWidget;
    area->setWidget(body);
    parent->addWidget(area, stretch);
    auto l = box(body, 0, 0, gap);
    auto bar = area->verticalScrollBar();
    QObject::connect(bar, &QScrollBar::rangeChanged, body,
                     [l](int lo, int hi) { l->setContentsMargins(0, 0, hi > lo ? 12 : 0, 0); });
    return l;
}
class AutoScroll : public QObject {
    QPointer<QAbstractScrollArea> area;
    QTimer timer;
    QPoint anchor;
    bool dragged = false;
    void stop() {
        timer.stop();
        area.clear();
        QApplication::restoreOverrideCursor();
    }

  public:
    AutoScroll() {
        connect(&timer, &QTimer::timeout, this, [this] {
            if (!area || !area->isVisible())
                return stop();
            auto d = QCursor::pos() - anchor;
            auto move = [this](QScrollBar *b, int distance) {
                if (std::abs(distance) <= 6)
                    return;
                dragged = true;
                b->setValue(b->value() +
                            (distance > 0 ? 1 : -1) * std::min(75, 1 + (std::abs(distance) - 6) / 7));
            };
            move(area->verticalScrollBar(), d.y());
            move(area->horizontalScrollBar(), d.x());
        });
        qApp->installEventFilter(this);
    }
    bool eventFilter(QObject *o, QEvent *event) override {
        auto t = event->type();
        if (timer.isActive()) {
            if (t == QEvent::ApplicationDeactivate || t == QEvent::Wheel || t == QEvent::KeyPress ||
                t == QEvent::MouseButtonPress || (o == area && t == QEvent::Hide)) {
                stop();
                return t == QEvent::MouseButtonPress || t == QEvent::KeyPress;
            }
            if (t == QEvent::MouseButtonRelease &&
                static_cast<QMouseEvent *>(event)->button() == Qt::MiddleButton) {
                if (dragged)
                    stop();
                return true;
            }
        } else if (t == QEvent::MouseButtonPress &&
                   static_cast<QMouseEvent *>(event)->button() == Qt::MiddleButton) {
            for (auto w = qobject_cast<QWidget *>(o); w; w = w->parentWidget()) {
                auto a = qobject_cast<QAbstractScrollArea *>(w);
                if (a && (a->verticalScrollBar()->maximum() || a->horizontalScrollBar()->maximum())) {
                    area = a;
                    anchor = static_cast<QMouseEvent *>(event)->globalPosition().toPoint();
                    dragged = false;
                    QApplication::setOverrideCursor(Qt::SizeAllCursor);
                    timer.start(16);
                    return true;
                }
            }
        }
        return false;
    }
};
class Window : public QMainWindow {
  public:
    Str page = "Library", title = "BeastManager — Chained Beasts", current;
    Obj state, updates;
    Str managerUpdate;
    QPointer<QPushButton> upgradeButton;
    bool busy = false, deploying = false, editing = false, writePending = false;
    Action afterDeployment;
    QVBoxLayout *list = nullptr;
    QLabel *count = nullptr;
    std::function<bool()> leave;
    Window() {
        setWindowTitle(title);
        resize(1140, 740);
        setMinimumSize(970, 650);
        draw();
    }
    void closeEvent(QCloseEvent *e) override {
        if (deploying || writePending || (editing && leave && !leave()))
            e->ignore();
        else
            e->accept();
    }
    void run(Action f) {
        try {
            f();
        } catch (const Str &err) {
            QMessageBox::warning(this, "Could not complete action", err);
            draw();
        }
    }
    bool ask(Str text) {
        return QMessageBox::question(this, "Chained Beasts", text) == QMessageBox::Yes;
    }
    QPushButton *btn(Str t, Action f, Str style = "") {
        struct MenuButton final : QPushButton {
            using QPushButton::QPushButton;
            void keyPressEvent(QKeyEvent *event) override {
                if ((event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter) &&
                    !(event->modifiers() & ~Qt::KeypadModifier)) {
                    if (!event->isAutoRepeat())
                        menu() ? showMenu() : click();
                    return;
                }
                QPushButton::keyPressEvent(event);
            }
        };
        auto b = new MenuButton(t);
        b->setObjectName(style);
        b->setCursor(Qt::PointingHandCursor);
        connect(b, &QPushButton::clicked, this, [this, f] { run(f); });
        return b;
    }
    void background(Obj q, std::function<void(QJsonValue)> done, bool quiet = false) {
        if (busy)
            return;
        busy = true;
        writePending = q["op"] == "activate" || q["op"] == "update" || q["op"] == "prepare";
        if (!quiet)
            centralWidget()->setEnabled(false);
        setWindowTitle("BeastManager — Checking releases…");
        // Only the GUI thread owns the window. Closing during a read-only
        // check disconnects its completion callback.
        auto result = std::make_shared<Obj>();
        auto thread = QThread::create([q, result] { *result = query(q); });
        connect(thread, &QThread::finished, this, [this, result, done, quiet] {
            auto finish = [this, result, done, quiet] {
                busy = false;
                writePending = false;
                centralWidget()->setEnabled(true);
                setWindowTitle(title);
                run([&] {
                    if (result->contains("error")) {
                        if (!quiet)
                            throw result->value("error").toString();
                    } else
                        done(result->value("result"));
                });
            };
            if (deploying)
                afterDeployment = finish;
            else
                finish();
        });
        connect(thread, &QThread::finished, thread, &QObject::deleteLater);
        thread->start();
    }
    Obj findMod(Str id) {
        for (QJsonValue v : state["mods"].toArray())
            if (v["id"] == id)
                return v.toObject();
        return {};
    }
    void apply(Str op, Str key = {}, Obj extra = {}) {
        extra["op"] = op;
        extra["key"] = key;
        bool need = op == "launch" ? !state["doorstop"].toBool() : !state["loader"].toBool();
        if (op == "toggle")
            need &= !findMod(key)["enabled"].toBool();
        else if (op == "switch") {
            for (QJsonValue p : state["profiles"].toArray())
                if (p["name"] == key)
                    need &= !p["ids"].toArray().isEmpty();
        } else if (op == "import")
            need &= extra.value("review")["old"].isNull() || !state["active"].toArray().isEmpty();
        else if (op == "remove")
            need &= state["active"].toArray().size() > (findMod(key)["enabled"].toBool() ? 1 : 0);
        else if (op != "launch")
            need &= !state["active"].toArray().isEmpty();
        if (need && op != "repair" && op != "undo" && op != "choose" && op != "auto" &&
            op != "vanilla") {
            if (!ask(op == "launch" ? "Install BepInEx before launch?"
                                    : "Install the bundled BepInEx 6 loader with these mods?"))
                return;
            extra["install"] = true;
        }
        call(extra);
        if (op == "launch") {
            if (!QDesktopServices::openUrl(QUrl("steam://rungameid/3569420")))
                throw Str("Steam could not open.");
        } else if (op == "vanilla") {
            QStringList args = {"-applaunch", "3569420", "--doorstop-enabled", "false"};
            Str exe = "steam";
#ifdef Q_OS_WIN
            exe = QSettings("HKEY_CURRENT_USER\\Software\\Valve\\Steam", QSettings::NativeFormat)
                      .value("SteamExe")
                      .toString();
#else
            if (QStandardPaths::findExecutable("steam").isEmpty() &&
                !QStandardPaths::findExecutable("flatpak").isEmpty()) {
                exe = "flatpak";
                args.prepend("com.valvesoftware.Steam");
                args.prepend("run");
            }
#endif
            QProcess proc;
            auto env = QProcessEnvironment::systemEnvironment();
            for (auto k : {"APPDIR", "APPIMAGE", "QT_PLUGIN_PATH", "QML2_IMPORT_PATH",
                           "QT_QPA_PLATFORM_PLUGIN_PATH", "LD_LIBRARY_PATH"})
                env.remove(k);
            proc.setProcessEnvironment(env);
            proc.setProgram(exe);
            proc.setArguments(args);
            if (!proc.startDetached())
                throw Str("Steam could not open.");
        } else
            draw();
    }
    void navigate(Str next) {
        page = next;
        draw();
    }
    void draw() {
        state = call({{"op", "view"}}).toObject();
        current = state["current"].toString();
        editing = false;
        leave = {};
        setAcceptDrops(true);
        auto center = new QWidget;
        auto h = new QHBoxLayout(center);
        h->setContentsMargins(0, 0, 0, 0);
        h->setSpacing(0);
        auto rail = new QFrame;
        rail->setObjectName("rail");
        rail->setFixedWidth(224);
        h->addWidget(rail);
        auto a = box(rail, 18, 28, 6);
        a->addWidget(label("  BEASTMANAGER", 18, "#ffc781", true));
        a->addWidget(label("   C H A I N E D   B E A S T S", 11, "#c6b5d4", true));
        a->addSpacing(35);
        a->addWidget(label("   ACTIVE PROFILE", 11, "#aba1ba", true));
        auto combo = new ProfileButton;
        combo->setObjectName("profile");
        combo->setFixedSize(188, 42);
        combo->setAccessibleName(current);
        combo->setToolTip(current);
        auto menu = new QMenu(combo);
        menu->setFixedWidth(188);
        for (QJsonValue p : state["profiles"].toArray()) {
            auto k = p["name"].toString();
            auto action = menu->addAction(
                menu->fontMetrics().elidedText(k, Qt::ElideRight, 142).replace("&", "&&"));
            connect(action, &QAction::triggered, this, [this, k] {
                if (k != current)
                    run([&] { apply("switch", k); });
            });
            if (k == current)
                menu->setDefaultAction(action);
        }
        combo->setMenu(menu);
        a->addWidget(combo);
        a->addSpacing(23);
        for (Str k : {"Library", "Profiles", "Settings"}) {
            auto nav = btn("   " + k, [this, k] { navigate(k); }, k == page ? "selected" : "nav");
            nav->setIcon(QIcon(glyph(k)));
            nav->setIconSize({20, 20});
            a->addWidget(nav);
        }
        a->addStretch();
        if (!managerUpdate.isEmpty()) {
            upgradeButton = btn("Update to v" + managerUpdate, [this] { upgrade(); }, "primary");
            a->addWidget(upgradeButton);
            a->addSpacing(6);
        }
        bool ok = state["detected"].toBool();
        a->addWidget(label(ok ? "  ●   Game detected" : "  ●   Select game folder", 13,
                           ok ? "#8ee0bc" : "#ffc781"));
        a->addWidget(label("  BeastManager v" + state["version"].toString(), 12, "#a69db6"));
        auto main = new QWidget;
        h->addWidget(main, 1);
        auto l = box(main, 32, 28, 20);
        row(l, {label(page, 30, "#f6f2fa", true), nullptr,
                btn("Check updates", [this] { checkUpdates(false); }),
                btn("+  Import ZIP", [this] { manual(); })});
        QLineEdit *search = nullptr;
        if (page == "Library") {
            auto banner = new Banner;
            banner->setFixedHeight(178);
            auto b = box(banner, 26, 20, 5);
            b->addWidget(label("S T E A M     /     " + current.toUpper(), 11, "#ffdbab", true));
            b->addWidget(label("Chained Beasts", 30, "#f6f2fa", true));
            b->addSpacing(8);
            auto launch = btn("Launch modded", [this] { apply("launch"); }, "primary");
            auto vanilla = btn("Play vanilla", [this] { apply("vanilla"); });
            launch->setFixedSize(166, 44);
            vanilla->setFixedSize(166, 44);
            row(b, {launch, vanilla, nullptr});
            l->addWidget(banner);
            search = new QLineEdit;
            search->setPlaceholderText("Search mods…");
            search->setFixedWidth(215);
            count =
                label(Str::number(state["active"].toArray().size()) + " enabled", 18, "#f6f2fa", true);
            auto heading = row(l, {count, nullptr, search});
            Array direct;
            for (QJsonValue r : updates)
                if (r["url"].isString())
                    direct.append(r);
            if (direct.size() > 1)
                heading->addWidget(btn("Update all", [this, direct] { installUpdates(direct); }));
        }
        list = ::scroll(l);
        if (page == "Library") {
            auto mods = state["mods"].toArray();
            auto cards = std::make_shared<QVector<QPair<Str, QWidget *>>>();
            cards->reserve(mods.size());
            for (QJsonValue item : mods) {
                auto obj = item.toObject();
                auto w = card(obj);
                list->addWidget(w);
                cards->append({obj["name"].toString().toLower(), w});
            }
            if (!cards->isEmpty()) {
                connect(search, &QLineEdit::textChanged, center, [cards](Str t) {
                    auto q = t.toLower();
                    for (const auto &entry : *cards)
                        entry.second->setVisible(entry.first.contains(q));
                });
            }
            if (mods.isEmpty()) {
                list->addWidget(
                    label("Your library is empty. Drop a mod ZIP here or import one from disk.", 16));
                row(list, {btn("Import ZIP", [this] { manual(); }, "primary"), nullptr});
            }
        } else if (page == "Profiles")
            profiles();
        else
            settings();
        list->addStretch();
        setCentralWidget(center);
    }
    QLabel *emblem(Obj mod = {}, int size = 32) {
        auto icon = new QLabel;
        icon->setObjectName("emblem");
        icon->setFixedSize(size, size);
        icon->setAlignment(Qt::AlignCenter);
        QPixmap image = mod.contains("icon") ? cachedIcon(mod["icon"].toString(), size - 8) : QPixmap();
        icon->setPixmap(image.isNull() ? glyph(mod.isEmpty() ? "Settings" : "mod", size - 12) : image);
        return icon;
    }
    QVBoxLayout *panel() {
        auto w = new QFrame;
        w->setObjectName("card");
        list->addWidget(w);
        return box(w, 18, 14, 11);
    }
    void toggle(Str k, QPushButton *b) {
        if (deploying || writePending)
            return;
        auto active = !findMod(k)["enabled"].toBool();
        bool install = active && !state["loader"].toBool();
        if (install && !ask("Install the bundled BepInEx 6 loader with these mods?"))
            return;
        deploying = true;
        centralWidget()->setEnabled(false);
        setWindowTitle("BeastManager — Applying changes…");
        b->setText(active ? "✓  Enabled" : "Disabled");
        b->setObjectName(active ? "on" : "");
        b->style()->unpolish(b);
        b->style()->polish(b);
        count->setText(Str::number(state["active"].toArray().size() + (active ? 1 : -1)) + " enabled");
        auto result = std::make_shared<Obj>();
        auto thread = QThread::create([k, install, result] {
            *result = query({{"op", "toggle"}, {"key", k}, {"install", install}});
        });
        connect(thread, &QThread::finished, this, [this, b, k, result] {
            setWindowTitle(title);
            deploying = false;
            centralWidget()->setEnabled(true);
            run([&] {
                state = call({{"op", "view"}}).toObject();
                bool enabled = findMod(k)["enabled"].toBool();
                b->setText(enabled ? "✓  Enabled" : "Disabled");
                b->setObjectName(enabled ? "on" : "");
                b->style()->unpolish(b);
                b->style()->polish(b);
                count->setText(Str::number(state["active"].toArray().size()) + " enabled");
            });
            if (result->contains("error"))
                QMessageBox::warning(this, "Could not change mod", result->value("error").toString());
            if (afterDeployment) {
                auto finish = std::move(afterDeployment);
                afterDeployment = {};
                finish();
            }
        });
        connect(thread, &QThread::finished, thread, &QObject::deleteLater);
        thread->start();
    }
    QWidget *card(Obj v) {
        auto frame = new QFrame;
        frame->setObjectName("card");
        auto l = box(frame, 20, 16, 9);
        auto k = v["id"].toString();
        bool active = v["enabled"].toBool();
        auto badge = new QLabel;
        badge->setObjectName("badge55");
        badge->setFixedSize(55, 55);
        badge->setAlignment(Qt::AlignCenter);
        QPixmap image = v.contains("icon") ? cachedIcon(v["icon"].toString(), 46) : QPixmap();
        badge->setPixmap(image.isNull() ? glyph("mod", 28) : image);
        auto r = row(l, {badge});
        auto col = new QVBoxLayout;
        r->addLayout(col, 1);
        auto heading = row(col, {label(v["name"].toString(), 17, "#f6f2fa", true),
                                 label("v" + v["version"].toString(), 13, "#b5a9c6"), nullptr});
        col->addWidget(label(v["description"].toString(k), 13, "#c3bbcf", false, true));
        if (!v["availableConfigs"].toArray().isEmpty())
            r->addWidget(btn("Configure", [this, v] {
                edit(v["availableConfigs"].toArray(), v["name"].toString(), 0);
            }));
        auto button = btn(active ? "✓  Enabled" : "Disabled", [] {}, active ? "on" : "");
        button->setFixedWidth(104);
        r->addWidget(button);
        connect(button, &QPushButton::clicked, this, [this, k, button] { toggle(k, button); });
        r->addWidget(btn("Remove", [this, k] {
            if (ask("Remove " + k + " from every profile? Configuration and backup files will remain."))
                apply("remove", k);
        }));
        auto scope = v["scope"].toString();
        auto foot = row(l, {label(scope == "host"    ? "Host only"
                                  : scope == "local" ? "Local only"
                                                     : "All players need this version",
                                  12, "#ccabdf"),
                            nullptr});
        auto home = v["home"].toString();
        if (!home.isEmpty()) {
            auto p = v["updates"].toObject()["provider"].toString();
            auto link = btn(Str(p == "github"   ? "GitHub"
                                : p == "gitlab" ? "GitLab"
                                : p == "nexus"  ? "Nexus Mods"
                                                : "Update feed") +
                                " ↗",
                            [home] { QDesktopServices::openUrl(QUrl(home)); }, "link");
            link->setToolTip(home);
            foot->addWidget(link);
        } else
            foot->addWidget(label("Local ZIP", 12, "#baaaca"));
        auto release = updates.value(k).toObject();
        if (!release.isEmpty() && release["previous"] == v["version"] &&
            release["source"] == v["updates"]) {
            auto direct = release["url"].isString();
            auto action = btn(
                Str(direct ? "Update to v" : "View v") + release["version"].toString(),
                [this, home, direct, release] {
                    if (direct)
                        installUpdates({release});
                    else
                        QDesktopServices::openUrl(QUrl(home));
                },
                "primary");
            action->setStyleSheet("padding:4px 9px;font-size:12px;border-radius:6px");
            heading->insertWidget(2, action);
        }
        return frame;
    }
    void nameProfile(bool rename) {
        bool ok;
        auto name = QInputDialog::getText(this, rename ? "Rename profile" : "Duplicate profile",
                                          "Profile name", QLineEdit::Normal, rename ? current : "", &ok);
        if (ok && (!rename || name != current))
            apply(rename ? "rename" : "duplicate", name);
    }
    void profiles() {
        row(list,
            {btn("Duplicate active", [this] { nameProfile(false); }), btn("Export", [this] { share(); }),
             btn("Import profile", [this] { openProfile(false); }),
             btn("Compare party", [this] { openProfile(true); }), nullptr});
        list->addWidget(
            label("Profiles share installed versions and settings. Unmanaged plugins stay active.", 14,
                  "#c3bbcf", false, true));
        pending();
        for (QJsonValue v : state["profiles"].toArray()) {
            auto k = v["name"].toString();
            auto ids = v["ids"].toArray();
            auto l = panel();
            auto h = row(l, {label(k, 18, "#f6f2fa", true)});
            if (k == current) {
                auto active = label("Active", 13, "#8ae5bd", true);
                active->setStyleSheet(active->styleSheet() +
                                      ";background:#243933;border-radius:9px;padding:4px 10px");
                h->addWidget(active);
            }
            h->addStretch();
            h->addWidget(
                label(Str::number(ids.size()) + (ids.size() == 1 ? " mod" : " mods"), 14, "#c3bbcf"));
            if (k == current)
                h->addWidget(btn("Rename", [this] { nameProfile(true); }));
            else {
                h->addWidget(btn("Delete", [this, k] {
                    if (ask("Delete profile " + k + "? Installed mods will remain available."))
                        apply("delete", k);
                }));
                h->addWidget(btn("Activate", [this, k] { apply("switch", k); }, "primary"));
            }
            if (ids.isEmpty()) {
                divider(l);
                l->addWidget(label("No mods enabled", 14, "#bcb1cb"));
            }
            for (auto id : ids) {
                auto mod = findMod(id.toString());
                divider(l);
                row(l, {emblem(mod), label(mod["name"].toString(), 15, "#f6f2fa", true), nullptr,
                        label("v" + mod["version"].toString(), 14, "#d3bfdc")});
            }
        }
    }
    void settings() {
        auto l = list;
        row(l, {label("Check for updates at startup"), nullptr,
                btn(state["auto"].toBool() ? "On" : "Off", [this] { apply("auto"); })});
        l->addWidget(label("Game folder", 18, "#f6f2fa", true));
        auto game = state["game"].toString();
        l->addWidget(label(game.isEmpty() ? "Game not detected" : game, 13, "#bcb1cb", false, true));
        auto choose = btn("Choose folder", [this] {
            auto path = QFileDialog::getExistingDirectory(this, "Chained Beasts", root);
            if (path.isEmpty() || QDir(path) == QDir(state["game"].toString()))
                return;
            if (!QFileInfo(path + "/ChainedBeasts.exe").isFile())
                throw Str("Invalid game folder");
            if (!state["owned"].toBool() ||
                ask("Disable all managed mods in the current game folder and switch folders? Your "
                    "existing profiles and configs will be kept. The new folder will start with an "
                    "empty profile."))
                apply("choose", path);
        });
        row(l,
            {choose,
             btn("Install / repair BepInEx",
                 [this] {
                     if (ask("Add missing BepInEx files? Existing configurations will be preserved.")) {
                         apply("repair");
                         QMessageBox::information(this, "Loader", "BepInEx files checked.");
                     }
                 }),
             btn("Undo last change",
                 [this] {
                     if (ask("Restore the previous manager state and affected game files?"))
                         apply("undo");
                 }),
             nullptr});
        l->addSpacing(14);
        l->addWidget(label("BepInEx configuration", 18, "#f6f2fa", true));
        if (state["configs"].toArray().isEmpty())
            l->addWidget(label("Launch the game with mods enabled to generate configuration files.", 14,
                               "#bcb1cb"));
        for (auto name : state["configs"].toArray()) {
            auto n = name.toString();
            Obj owner;
            for (QJsonValue m : state["mods"].toArray())
                for (auto config : m["configs"].toArray())
                    if (config.toString().toLower() == n.toLower())
                        owner = m.toObject();
            auto t = owner.value("name").toString(
                n.toLower() == "bepinex.cfg" ? "BepInEx" : QFileInfo(n).completeBaseName());
            auto line = row(panel(), {emblem(owner, 42)});
            auto details = new QVBoxLayout;
            details->setSpacing(3);
            details->addWidget(label(t, 16, "#f6f2fa", true));
            details->addWidget(label(n, 14, "#c3bbcf"));
            line->addLayout(details, 1);
            auto b = btn("Edit", [this, t, n] { edit({n}, t, 0); });
            b->setAccessibleName("Edit " + n);
            b->setFixedWidth(78);
            line->addWidget(b);
        }
#ifdef Q_OS_LINUX
        l->addSpacing(14);
        l->addWidget(label("Steam Play / Proton", 18, "#f6f2fa", true));
        l->addWidget(label("In Steam, open Chained Beasts → Properties → General → Launch Options.", 13,
                           "#c3bbcf"));
        auto option = new QLineEdit("WINEDLLOVERRIDES=\"winhttp.dll=n,b\" %command%");
        option->setReadOnly(true);
        option->setAccessibleName("Proton launch options");
        row(l, {option, btn("Copy", [option] { QApplication::clipboard()->setText(option->text()); })});
#endif
    }
#include "config.hpp"
#include "share.hpp"
#include "updates.hpp"
};
extern "C" void unlock_update() {
    appLock->unlock();
}
extern "C" int run_ui(int argc, char **argv, const char *style, const char *dir) {
    QApplication app(argc, argv);
    AutoScroll scrolling;
    root = Str::fromUtf8(dir);
    app.setApplicationName("BeastManager");
    app.setStyle("Fusion");
    app.setStyleSheet(Str::fromUtf8(style));
    app.setWindowIcon(QIcon(QCoreApplication::applicationDirPath() + "/assets/beastmanager.ico"));
    QLockFile lock(root + "/manager.lock");
    appLock = &lock;
    if (app.arguments().size() == 3 && app.arguments()[1] == "--finish-update") {
        QDir target(root);
        target.cdUp();
        target.cdUp();
        QLockFile targetLock(target.filePath("manager.lock"));
        if (!targetLock.tryLock(30000))
            return 1;
        appLock = &targetLock;
        try {
            call({{"op", "finish"}, {"file", app.arguments()[2]}});
            return 0;
        } catch (const Str &e) {
            QMessageBox::warning(nullptr, "BeastManager update failed", e);
            return 1;
        }
    }
    if (!lock.tryLock(0)) {
        QMessageBox::warning(nullptr, "Chained Beasts",
                             "Manager already running or folder is read-only.");
        return 1;
    }
    try {
        Window w;
        bool preview = app.arguments().contains("--preview");
        if (preview) {
            w.setAttribute(Qt::WA_DontShowOnScreen);
            if (app.arguments().contains("--minimum"))
                w.resize(970, 650);
        }
        w.show();
        app.setApplicationVersion(w.state["version"].toString());
        if (preview) {
            QDir(root).mkpath(".build");
            for (Str page : {"Library", "Profiles", "Settings"}) {
                w.navigate(page);
                for (int n = 0; n < 4; n++)
                    app.processEvents();
                w.grab().save(root + "/.build/" + page + ".png");
            }
            if (app.arguments().contains("--config-preview")) {
                for (QJsonValue v : w.state["mods"].toArray()) {
                    auto files = v["availableConfigs"].toArray();
                    for (int i = 0; i < files.size(); i++) {
                        w.edit(files, v["name"].toString(), i);
                        for (int n = 0; n < 4; n++)
                            app.processEvents();
                        w.grab().save(root + "/.build/Config" + Str::number(i) + ".png");
                    }
                    if (!files.isEmpty())
                        break;
                }
            }
            return 0;
        }
        auto args = app.arguments();
        if (args.size() == 3 && (args[1] == "--image-updated" || args[1] == "--updated")) {
            call({{"op", "ready"}, {"stage", args[2]}});
        }
        if (w.state["auto"].toBool())
            w.checkUpdates(true);
        return app.exec();
    } catch (const Str &e) {
        QMessageBox::warning(nullptr, "Chained Beasts", e);
        return 1;
    }
}
