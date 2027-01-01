class Switch : public QAbstractButton {
  public:
    Switch() {
        setFixedSize(54, 32);
        setCheckable(true);
        setCursor(Qt::PointingHandCursor);
        setFocusPolicy(Qt::StrongFocus);
    }
    void paintEvent(QPaintEvent *) override {
        bool on = isChecked();
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing);
        if (hasFocus())
            p.setPen(QColor("#ffcc82"));
        else
            p.setPen(Qt::NoPen);
        p.setBrush(QColor(on ? "#89e1bb" : "#514c60"));
        p.drawRoundedRect(2, 2, 50, 28, 14, 14);
        p.setPen(Qt::NoPen);
        p.setBrush(QColor(on ? "#16372c" : "#e4dced"));
        p.drawEllipse(on ? 28 : 6, 6, 20, 20);
    }
};
struct Editor {
    Obj changes, errors;
    Str section;
    QMap<Str, QLabel *> groups;
    QMap<Str, QPushButton *> links;
    QList<QFrame *> cards;
    QPlainTextEdit *raw = nullptr;
    QLabel *status = nullptr;
    QPushButton *save = nullptr;
    bool dirty = false;
    void refresh() {
        if (!save)
            return;
        auto n = changes.size();
        dirty = raw ? raw->document()->isModified() : n > 0;
        save->setEnabled(dirty && errors.isEmpty());
        Str message = "Close Chained Beasts before saving.";
        if (!errors.isEmpty())
            message = "Check " + errors.begin().value().toString();
        else if (dirty)
            message = raw ? "Unsaved changes"
                          : Str::number(n) + (n == 1 ? " unsaved change" : " unsaved changes");
        status->setText(message);
    }
};
void setting(QVBoxLayout *body, Obj f, std::shared_ptr<Editor> ed) {
    Str section = f["section"].toString(), key = f["key"].toString(), name = f["title"].toString(),
        kind = f["kind"].toString(), desc = f["description"].toString();
    if (!ed->groups.contains(section)) {
        auto t = label(section, 16, "#ffcc8a", true);
        ed->groups[section] = t;
        body->addWidget(t);
    }
    auto frame = new QFrame;
    frame->setObjectName("card");
    ed->cards << frame;
    body->addWidget(frame);
    auto l = box(frame, 18, 18, 9);
    auto h = row(l, {});
    auto heading = label(name, 16, "#f6f2fa", true, true);
    heading->setToolTip(key);
    h->addWidget(heading, 1);
    auto reset = new QPushButton("Reset", frame);
    reset->setObjectName("subtle");
    reset->setCursor(Qt::PointingHandCursor);
    auto def = f["default"].toString();
    auto initial = f["value"].toString();
    auto limits = f["limits"].toArray();
    auto defLabel = def.isEmpty() ? Str("(empty)") : def;
    if (f.contains("default")) {
        reset->setToolTip("Default: " + defLabel);
        h->addWidget(reset);
    } else
        reset->hide();
    QStringList choices;
    for (auto c : f["choices"].toArray())
        choices << c.toString();
    frame->setProperty("section", section);
    frame->setProperty(
        "search",
        (section + " " + key + " " + name + " " + desc + " " + choices.join(" ")).toCaseFolded());
    auto warning = label("", 13, "#ffac98", false, true);
    auto id = Str::number(f["index"].toInt());
    QSlider *slider = nullptr;
    if (f["slider"].toBool() && choices.isEmpty()) {
        slider = new QSlider(Qt::Horizontal);
        slider->setRange(limits.at(0).toString().toInt(), limits.at(1).toString().toInt());
        slider->setFixedWidth(155);
    }
    auto change = [=](Str value) {
        auto error = call({{"op", "validate"}, {"field", f}, {"value", value}}).toString();
        if (error.isEmpty()) {
            ed->errors.remove(id);
            if (slider) {
                QSignalBlocker block(slider);
                slider->setValue(value.toInt());
            }
        } else
            ed->errors[id] = section + " / " + key;
        if (value == initial)
            ed->changes.remove(id);
        else
            ed->changes[id] = value;
        reset->setEnabled(value != def);
        warning->setText(error);
        warning->setVisible(!error.isEmpty());
        ed->refresh();
    };
    std::function<void(Str)> set;
    if (f["flags"].toBool()) {
        QList<QCheckBox *> checks;
        QHBoxLayout *line = nullptr;
        for (int i = 0; i < choices.size(); i++) {
            if (i % 3 == 0)
                line = row(l, {});
            auto c = new QCheckBox(Str(choices[i]).replace("&", "&&"));
            checks << c;
            line->addWidget(c, 1);
        }
        for (int i = 0; i < checks.size(); i++)
            connect(checks[i], &QCheckBox::toggled, frame, [=](bool on) {
                auto special = [](Str s) { return s == "All" || s == "None"; };
                QStringList selected;
                for (int n = 0; n < checks.size(); n++) {
                    if (on && n != i && (special(choices[i]) || special(choices[n]))) {
                        QSignalBlocker block(checks[n]);
                        checks[n]->setChecked(false);
                    }
                    if (checks[n]->isChecked())
                        selected << choices[n];
                }
                change(selected.join(", "));
            });
        set = [=](Str v) {
            auto a = v.split(',');
            for (auto &x : a)
                x = x.trimmed();
            for (int i = 0; i < checks.size(); i++) {
                QSignalBlocker block(checks[i]);
                checks[i]->setChecked(a.contains(choices[i]));
            }
            change(v);
        };
    } else if (!choices.isEmpty()) {
        auto b = new QPushButton;
        b->setAccessibleName(name);
        b->setFixedWidth(220);
        b->setCursor(Qt::PointingHandCursor);
        auto menu = new QMenu(b);
        menu->setMinimumWidth(220);
        b->setMenu(menu);
        h->addWidget(b);
        set = [=](Str v) {
            b->setText(b->fontMetrics().elidedText(v, Qt::ElideRight, 166).replace("&", "&&"));
            b->setToolTip(v);
            change(v);
        };
        for (auto c : choices)
            menu->addAction(Str(c).replace("&", "&&"), frame, [=] { set(c); });
    } else if (kind == "Boolean") {
        auto b = new Switch;
        b->setAccessibleName(name);
        h->addWidget(b);
        connect(b, &Switch::toggled, frame, [=](bool on) { change(on ? "true" : "false"); });
        set = [=](Str v) {
            QSignalBlocker block(b);
            b->setChecked(v.toLower() == "true");
            change(v);
        };
    } else {
        auto c = new QLineEdit;
        c->setAccessibleName(name);
        c->setMaxLength(std::max<qsizetype>({32767, initial.size(), def.size()}));
        if (slider) {
            connect(slider, &QSlider::valueChanged, c, [=](int n) { c->setText(Str::number(n)); });
            h->addWidget(slider);
        }
        if (kind == "String")
            l->addWidget(c);
        else {
            c->setFixedWidth(128);
            h->addWidget(c);
        }
        connect(c, &QLineEdit::textChanged, frame, change);
        set = [=](Str v) {
            QSignalBlocker block(c);
            c->setText(v);
            change(v);
        };
    }
    if (!desc.isEmpty())
        l->addWidget(label(desc, 14, "#cec6dc", false, true));
    QStringList details;
    if (!limits.isEmpty())
        details << "Range  " + limits.at(0).toString() + " – " + limits.at(1).toString();
    if (f.contains("default"))
        details << "Default  " + defLabel;
    if (!details.isEmpty())
        l->addWidget(label(details.join("     ·     "), 13, "#afa1c4", false, true));
    l->addWidget(warning);
    connect(reset, &QPushButton::clicked, frame, [=] { set(def); });
    set(initial);
}
void edit(Array paths, Str name, int index) {
    auto key = paths.at(index).toString();
    auto info = call({{"op", "config"}, {"key", key}}).toObject();
    auto fields = info["fields"].toArray();
    auto ed = std::make_shared<Editor>();
    editing = true;
    setAcceptDrops(false);
    auto center = new QWidget;
    center->setStyleSheet(R"STYLE(
            QPushButton#subtle {color:#d7bce8;background:transparent;border:none;padding:6px 9px}
            QPushButton#subtle:hover {background:#392e49}
            QPushButton#subtle:disabled {color:#9389a1}
            QPushButton#primary:disabled {background:#3a3444;color:#bab2c8}
            QCheckBox {background:transparent;spacing:8px}
            QCheckBox::indicator {width:17px;height:17px;border:1px solid #807491;border-radius:4px}
            QCheckBox::indicator:checked {background:#94e4bf;border:3px solid #436f61;width:13px;height:13px}
            QLineEdit:focus,QPlainTextEdit:focus {border:1px solid #ffc171}
            QPlainTextEdit {font:14px Consolas}
            QSlider {background:transparent}
            QSlider::groove:horizontal {height:5px;background:#554c64}
            QSlider::sub-page:horizontal {background:#f7bd77}
            QSlider::handle:horizontal {background:#ffcd91;width:15px;margin:-5px 0;border-radius:7px}
        )STYLE");
    auto outer = new QHBoxLayout(center);
    outer->setContentsMargins(0, 0, 0, 0);
    outer->setSpacing(0);
    auto rail = new QFrame;
    rail->setObjectName("rail");
    rail->setFixedWidth(224);
    outer->addWidget(rail);
    auto left = box(rail, 18, 18, 14);
    leave = [ed, center] {
        return !ed->dirty ||
               QMessageBox::question(center, "Unsaved changes", "Discard your unsaved changes?",
                                     QMessageBox::Discard | QMessageBox::Cancel,
                                     QMessageBox::Cancel) == QMessageBox::Discard;
    };
    auto back = [this] {
        if (leave())
            draw();
    };
    left->addWidget(btn("←  " + page, back, "nav"));
    left->addSpacing(10);
    left->addWidget(label("CONFIGURATION", 11, "#ffc781", true));
    if (paths.size() > 1) {
        auto files = new QPushButton;
        files->setText(files->fontMetrics().elidedText(key, Qt::ElideMiddle, 140));
        files->setToolTip(key);
        auto menu = new QMenu(files);
        for (int i = 0; i < paths.size(); i++)
            menu->addAction(paths.at(i).toString(), center, [=, this] {
                if (i != index && leave())
                    run([&] { edit(paths, name, i); });
            });
        files->setMenu(menu);
        left->addWidget(files);
    }
    auto nav = ::scroll(left, 10, 1);
    auto area = qobject_cast<QScrollArea *>(left->itemAt(left->count() - 1)->widget());
    area->viewport()->setObjectName("railViewport");
    area->widget()->setObjectName("scrollBody");
    area->setStyleSheet("QScrollArea, QWidget#railViewport, QWidget#scrollBody {background:#1b1924}");
    left->addWidget(label("Shared by all profiles", 13, "#bcb1cb"));
    auto main = new QWidget;
    outer->addWidget(main, 1);
    auto l = box(main, 28, 28, 14);
    auto header = row(l, {});
    header->addWidget(label(name, 26, "#f6f2fa", true, true), 1);
    auto payload = [ed, key, info](Str op) {
        Obj q{{"op", op}, {"key", key}, {"hash", info["hash"]}, {"changes", ed->changes}};
        if (ed->raw)
            q["raw"] = ed->raw->toPlainText();
        return q;
    };
    auto commit = [this](Obj q) {
        try {
            call(q);
            return true;
        } catch (const Str &e) {
            QMessageBox::warning(this, "Could not save settings", e);
            return false;
        }
    };
    if (!fields.isEmpty())
        header->addWidget(btn("Edit as text", [=, this] {
            if (!ed->errors.isEmpty()) {
                QMessageBox::warning(this, "Check settings",
                                     "Correct invalid values before switching to text mode.");
                return;
            }
            QDialog d(center);
            d.setWindowTitle(key);
            d.resize(780, 540);
            auto content = box(&d, 18, 18, 10);
            content->addWidget(
                label("Raw text edits bypass field validation. Cancel to return to your draft.", 13,
                      "#ffcf96"));
            auto editor = new QPlainTextEdit(call(payload("draft")).toString());
            content->addWidget(editor);
            row(content, {nullptr, btn("Cancel", [&] { d.reject(); }),
                          btn(
                              "Save changes",
                              [&] {
                                  auto q = payload("saveConfig");
                                  q["raw"] = editor->toPlainText();
                                  if (commit(q))
                                      d.accept();
                              },
                              "primary")});
            if (d.exec())
                draw();
        }));
    l->addWidget(label(key, 13, "#c2b5ce", false, true));
    if (!fields.isEmpty()) {
        auto search = new QLineEdit;
        search->setPlaceholderText("Search settings and descriptions…");
        search->setClearButtonEnabled(true);
        l->addWidget(search);
        if (info["skipped"].toInt())
            l->addWidget(label("Some entries need text mode. They will be preserved when you save.", 13,
                               "#ffd296", false, true));
        auto body = ::scroll(l, 10, 1);
        auto view = qobject_cast<QScrollArea *>(l->itemAt(l->count() - 1)->widget());
        view->widget()->setObjectName("scrollBody");
        view->widget()->setStyleSheet("QWidget#scrollBody {background:transparent}");
        QStringList sections = {""};
        for (QJsonValue f : fields) {
            auto s = f["section"].toString();
            if (!sections.contains(s))
                sections << s;
            setting(body, f.toObject(), ed);
        }
        auto empty = label("No matching settings. Try another search or section.", 14, "#bfafcf");
        body->addWidget(empty);
        body->addStretch();
        auto filter = [=] {
            auto query = search->text().trimmed().toCaseFolded();
            QSet<Str> shown;
            for (auto w : ed->cards) {
                auto s = w->property("section").toString();
                bool visible = (ed->section.isEmpty() || ed->section == s) &&
                               w->property("search").toString().contains(query);
                w->setVisible(visible);
                if (visible)
                    shown.insert(s);
            }
            for (auto s : ed->groups.keys())
                ed->groups[s]->setVisible(shown.contains(s));
            for (auto s : ed->links.keys()) {
                auto b = ed->links[s];
                b->setObjectName(s == ed->section ? "selected" : "nav");
                b->style()->unpolish(b);
                b->style()->polish(b);
            }
            empty->setVisible(shown.isEmpty());
            view->verticalScrollBar()->setValue(0);
        };
        for (auto s : sections) {
            auto t = s.isEmpty() ? Str("All settings") : s;
            auto b = btn(
                "",
                [=] {
                    ed->section = s;
                    filter();
                },
                "nav");
            b->setText(b->fontMetrics().elidedText(t, Qt::ElideRight, 150).replace("&", "&&"));
            b->setToolTip(t);
            ed->links[s] = b;
            nav->addWidget(b);
        }
        connect(search, &QLineEdit::textChanged, center, filter);
        filter();
        new QShortcut(QKeySequence::Find, center, [search] { search->setFocus(); });
    } else {
        nav->addWidget(label("Text editor", 15, "#f6f2fa", true));
        l->addWidget(label("This file opened in text mode. Review changes before saving.", 14, "#ffcf96",
                           false, true));
        ed->raw = new QPlainTextEdit(info["text"].toString());
        connect(ed->raw, &QPlainTextEdit::textChanged, center, [ed] { ed->refresh(); });
        l->addWidget(ed->raw, 1);
    }
    nav->addStretch();
    auto footer = row(l, {});
    ed->status = label("", 13, "#c6bcd5", false, true);
    footer->addWidget(ed->status, 1);
    footer->addWidget(btn("Cancel", back));
    ed->save = btn(
        "Save changes",
        [=, this] {
            if (commit(payload("saveConfig")))
                draw();
        },
        "primary");
    footer->addWidget(ed->save);
    new QShortcut(QKeySequence::Save, center, [ed] { ed->save->click(); });
    ed->refresh();
    setCentralWidget(center);
}
