bool shareBusy() {
    if (busy)
        QMessageBox::information(this, "Profiles", "Please wait for the current check to finish.");
    return busy;
}
void dragEnterEvent(QDragEnterEvent *e) override {
    auto urls = e->mimeData()->urls();
    if (busy || deploying || urls.isEmpty())
        return;
    for (auto u : urls)
        if (!u.isLocalFile() ||
            (!u.toLocalFile().endsWith(".zip", Qt::CaseInsensitive) &&
             !(urls.size() == 1 && u.toLocalFile().endsWith(".json", Qt::CaseInsensitive))))
            return;
    e->acceptProposedAction();
}
void dropEvent(QDropEvent *e) override {
    QStringList paths;
    for (auto url : e->mimeData()->urls())
        if (url.isLocalFile())
            paths << url.toLocalFile();
    if (!paths.isEmpty()) {
        e->acceptProposedAction();
        run([&] { importPaths(paths); });
    }
}
void manual() {
    auto paths =
        QFileDialog::getOpenFileNames(this, "Import mods or bundle", root, "Mod packages (*.zip *.ZIP)");
    if (!paths.isEmpty())
        importPaths(paths);
}
void singleZip(Str path) {
    auto review = call({{"op", "inspect"}, {"key", path}}).toObject();
    auto v = review["meta"].toObject(), old = review["old"].toObject();
    auto name = v["name"].toString(), version = v["version"].toString(),
         origin = review["home"].toString();
    if (origin.isEmpty())
        origin = "Local ZIP";
    auto conflicts = review["approved"].toObject().keys();
    if (!conflicts.isEmpty()) {
        QMessageBox d(this);
        d.setWindowTitle("Existing installation detected");
        d.setIcon(QMessageBox::Warning);
        d.setTextFormat(Qt::PlainText);
        d.setText("Back up existing files and install " + name + " " + version + "?");
        auto preview = conflicts.mid(0, 3).join("\n");
        if (conflicts.size() > 3)
            preview += "\n… and " + Str::number(conflicts.size() - 3) + " more";
        d.setInformativeText(
            "These files differ from the ZIP and are outside BeastManager’s control:\n\n" + preview +
            "\n\nA verified copy will be saved in data/backups before replacement.\nUpdate source: " +
            origin + "\nOnly install trusted packages.");
        d.setDetailedText(conflicts.join("\n"));
        auto replace = d.addButton("Back up and replace", QMessageBox::AcceptRole);
        auto cancel = d.addButton(QMessageBox::Cancel);
        d.setDefaultButton(cancel);
        d.setEscapeButton(cancel);
        d.exec();
        if (d.clickedButton() != replace)
            return;
    } else {
        auto action =
            Str(review["same"].toBool() ? "Manage existing installation" : "Install and enable");
        Str prompt = action + " — " + name + " " + version + "?\n\nUpdates: " + origin +
                     "\n\nOnly install trusted plugins. They run with your account permissions.";
        if (!old.isEmpty()) {
            auto prev = old["version"].toString();
            auto cmp = QVersionNumber::compare(QVersionNumber::fromString(version),
                                               QVersionNumber::fromString(prev));
            action = cmp > 0 ? "Update" : cmp < 0 ? "Downgrade" : "Replace";
            prompt = action + " " + name + " across all profiles?\n\n" + prev + " → " + version +
                     "\nUpdates: " + origin + "\n\nOnly import trusted packages.";
            if (old["updates"] != v["updates"])
                prompt += "\n\nThe update source will change.";
        }
        if (!ask(prompt))
            return;
    }
    apply("import", path, {{"review", review}});
}
void importPaths(QStringList paths) {
    if (shareBusy())
        return;
    if (paths.size() == 1 && paths.first().endsWith(".json", Qt::CaseInsensitive))
        return openProfile(false, paths.first());
    auto files = Array::fromStringList(paths);
    auto batch = call({{"op", "batch"}, {"paths", files}}).toObject();
    if (batch.contains("profile"))
        return openProfile(false, batch["profile"].toString());
    Array options;
    auto items = batch["items"].toObject();
    for (QJsonValue job : call({{"op", "pending"}}).toArray()) {
        for (QJsonValue need : job["missing"].toArray())
            if (items.contains(need["id"].toString())) {
                options.append(job);
                break;
            }
    }
    if (batch["single"].toBool() && options.isEmpty())
        return singleZip(paths.first());
    QDialog d(this);
    d.setWindowTitle("Import mods");
    d.resize(590, 450);
    auto l = box(&d, 24, 22, 14);
    l->addWidget(label("Import mods", 22, "#f6f2fa", true));
    auto picker = new QComboBox;
    for (QJsonValue job : options)
        picker->addItem("Pending · " + job["job"]["name"].toString());
    int create = options.size();
    picker->addItem("Create a new profile");
    for (QJsonValue p : state["profiles"].toArray())
        picker->addItem("Add to " + p["name"].toString(), p["name"].toString());
    row(l, {label("Destination"), picker});
    auto field = new QLineEdit;
    field->setPlaceholderText("Enter a unique profile name");
    l->addWidget(field);
    auto cards = ::scroll(l, 8, 1);
    QMap<Str, QLabel *> statuses;
    for (auto key : batch["order"].toArray()) {
        auto k = key.toString();
        auto meta = items.value(k)["meta"];
        auto frame = new QFrame;
        frame->setObjectName("card");
        auto parts = box(frame, 14, 12, 5);
        parts->addWidget(label(meta["name"].toString() + "   v" + meta["version"].toString(), 15,
                               "#f6f2fa", true, true));
        statuses[k] = label("", 13, "#cec5dc", false, true);
        parts->addWidget(statuses[k]);
        cards->addWidget(frame);
    }
    cards->addStretch();
    auto hint = label("", 13, "#ffc781", false, true);
    l->addWidget(hint);
    auto confirm = btn("Import", [&] { d.accept(); }, "primary");
    confirm->setDefault(true);
    if (options.isEmpty())
        picker->setCurrentIndex(std::max(0, picker->findData(current)));
    row(l, {nullptr, btn("Cancel", [&] { d.reject(); }), confirm});
    auto refresh = [&] {
        int i = picker->currentIndex();
        bool pending = i < create;
        field->setVisible(i == create);
        confirm->setEnabled(i != create || unique(field->text().trimmed()));
        confirm->setText(pending ? "Add matching ZIPs" : "Import & activate");
        for (auto k : statuses.keys()) {
            auto old = findMod(k);
            auto status = items.value(k)["home"].toString();
            if (status.isEmpty())
                status = "Local ZIP";
            bool needed = false;
            if (pending)
                for (QJsonValue m : options.at(i)["missing"].toArray())
                    if (m["id"] == k)
                        needed = true;
            if (pending && !needed)
                status = "Skip · not required";
            else if (!old.isEmpty())
                status += "  ·  Replaces v" + old["version"].toString() + " across profiles";
            statuses[k]->setText(k + "   ·   " + status);
        }
        hint->setText(pending ? "Only matching builds will be staged. Review before activating."
                              : "Only install trusted mods. They run with your permissions. This "
                                "activates the selected profile, keeps its other mods and installs "
                                "BepInEx if needed. Versions are shared across profiles.");
    };
    connect(picker, &QComboBox::currentIndexChanged, &d, refresh);
    connect(field, &QLineEdit::textChanged, &d, refresh);
    refresh();
    if (!d.exec())
        return;
    int i = picker->currentIndex();
    if (i < create)
        return addShared(options.at(i)["job"].toObject(), paths);
    call({{"op", "batch"},
          {"paths", files},
          {"batch", items},
          {"new", i == create},
          {"name", i == create ? field->text().trimmed() : picker->currentData().toString()}});
    navigate("Profiles");
}
bool unique(Str name) {
    if (name.trimmed().isEmpty())
        return false;
    for (QJsonValue p : state["profiles"].toArray())
        if (p["name"] == name)
            return false;
    return true;
}
bool shareDialog(Str heading, Str text, Array lines, Str action, Str option, bool &checked,
                 Str *name = nullptr) {
    QDialog d(this);
    d.setWindowTitle(heading);
    d.resize(660, 590);
    auto l = box(&d, 24, 22, 14);
    l->addWidget(label(heading, 22, "#f6f2fa", true));
    l->addWidget(label(text, 14, "#cec5dc", false, true));
    QLineEdit *field = nullptr;
    if (name) {
        field = new QLineEdit(*name);
        field->setPlaceholderText("New profile name");
        row(l, {label("Profile name"), field});
    }
    auto cards = ::scroll(l, 8, 1);
    for (QJsonValue line : lines) {
        auto w = new QFrame;
        w->setObjectName("card");
        auto parts = box(w, 14, 12, 5);
        for (int i = 0; i < 2; i++) {
            auto t = label(line[i].toString(), i ? 13 : 15,
                           i ? (line[2].toBool() ? "#ffc781" : "#bfb6d0") : "#f6f2fa", !i, true);
            t->setTextInteractionFlags(Qt::TextSelectableByMouse);
            parts->addWidget(t);
        }
        cards->addWidget(w);
    }
    cards->addStretch();
    QCheckBox *toggle = nullptr;
    if (!option.isEmpty()) {
        toggle = new QCheckBox(option);
        toggle->setChecked(checked);
        l->addWidget(toggle);
    }
    auto confirm = btn(action, [&] { d.accept(); }, "primary");
    confirm->setDefault(true);
    if (field) {
        auto validate = [&] {
            bool ok = unique(field->text().trimmed());
            confirm->setEnabled(ok);
            field->setToolTip(ok ? "" : "Choose a unique profile name");
        };
        connect(field, &QLineEdit::textChanged, &d, validate);
        validate();
        field->selectAll();
        field->setFocus();
    }
    row(l, {nullptr, btn("Cancel", [&] { d.reject(); }), confirm});
    if (!d.exec())
        return false;
    if (name)
        *name = field->text().trimmed();
    checked = toggle && toggle->isChecked();
    return true;
}
void share() {
    if (shareBusy())
        return;
    QDialog dialog(this);
    dialog.setWindowTitle("Export profile");
    dialog.resize(660, 590);
    auto l = box(&dialog, 24, 22, 14);
    l->addWidget(label("Export " + current, 22, "#f6f2fa", true));
    auto status = label("Checking downloads? You can save a local ZIP now.", 14, "#cec5dc", false, true);
    l->addWidget(status);
    auto cards = ::scroll(l, 8, 1);
    QMap<Str, QLabel *> checks;
    for (auto id : state["active"].toArray()) {
        auto m = findMod(id.toString());
        auto frame = new QFrame;
        frame->setObjectName("card");
        auto parts = box(frame, 14, 12, 5);
        parts->addWidget(label(m["name"].toString() + "   v" + m["version"].toString(), 15,
                               "#f6f2fa", true, true));
        auto result = label("Checking?", 13, "#bfb6d0", false, true);
        checks.insert(id.toString(), result);
        parts->addWidget(result);
        QStringList configs;
        for (auto n : m["availableConfigs"].toArray())
            configs << n.toString();
        if (!configs.isEmpty())
            parts->addWidget(label("Settings: " + configs.join(", "), 13, "#cec5dc", false, true));
        cards->addWidget(frame);
    }
    cards->addStretch();
    auto settings = new QCheckBox("Include saved mod settings");
    settings->setChecked(true);
    l->addWidget(settings);
    auto missing = new QCheckBox("Include unavailable mods in the exported ZIP");
    l->addWidget(missing);
    missing->hide();
    l->addWidget(label("Local ZIP includes every active mod for offline use. Review settings for "
                       "private values and only redistribute mods you have permission to share.",
                       13, "#ffc781", false, true));
    auto save = btn("Export JSON", [&] { dialog.accept(); }, "primary");
    save->setEnabled(false);
    save->setDefault(true);
    auto local = btn("Save local ZIP", [&] { dialog.done(2); });
    row(l, {local, nullptr, btn("Cancel", [&] { dialog.reject(); }), save});
    settings->setFocus();
    connect(missing, &QCheckBox::toggled, save, [save](bool on) {
        save->setText(on ? "Export ZIP" : "Export JSON");
    });

    // The worker only owns its result. Closing the dialog disconnects the UI callback.
    auto result = std::make_shared<Obj>();
    auto worker = QThread::create([result] { *result = query({{"op", "export"}, {"settings", false}}); });
    Obj job;
    connect(worker, &QThread::finished, &dialog, [=, &job] {
        if (result->contains("error")) {
            status->setText(result->value("error").toString());
            for (auto check : checks)
                check->setText("Check failed");
            return;
        }
        job = result->value("result").toObject();
        auto errors = job.value("errors").toObject();
        for (auto it = checks.begin(); it != checks.end(); ++it)
            it.value()->setText(errors.value(it.key()).toString("Verified download"));
        missing->setVisible(!errors.isEmpty());
        status->setText(errors.isEmpty() ? "All downloads verified."
                         : Str("%1 unavailable. Include them below or send just the JSON.").arg(errors.size()));
        save->setEnabled(true);
    });
    connect(worker, &QThread::finished, worker, &QObject::deleteLater);
    worker->start();
    int choice = dialog.exec();
    if (!choice)
        return;
    bool offline = choice == 2;
    bool bundle = offline || missing->isChecked();
    auto path = QFileDialog::getSaveFileName(this, "Export profile",
                    root + (bundle ? "/profile.zip" : "/profile.json"),
                    bundle ? "Profile bundle (*.zip)" : "JSON (*.json)");
    if (!path.isEmpty())
        call({{"op", offline ? "saveLocal" : "saveProfile"}, {"settings", settings->isChecked()},
              {"path", path}, {"bundle", bundle}, {"job", job}});
}
void openProfile(bool compare, Str path = {}) {
    if (shareBusy())
        return;
    if (path.isEmpty() && !compare) {
        auto paths = QFileDialog::getOpenFileNames(this, "Import profile or mod ZIPs", root,
                                                  "Profile or mod ZIPs (*.json *.zip *.ZIP)");
        if (paths.size() > 1) {
            for (const auto &file : paths)
                if (!file.endsWith(".zip", Qt::CaseInsensitive))
                    throw Str("Select one profile JSON or multiple mod ZIPs.");
            return importPaths(paths);
        }
        path = paths.value(0);
    } else if (path.isEmpty())
        path = QFileDialog::getOpenFileName(this, "Open profile", root, "Profiles (*.json *.zip *.ZIP)");
    if (path.isEmpty())
        return;
    auto review = call({{"op", "openProfile"}, {"path", path}, {"compare", compare}});
    if (compare)
        QMessageBox::information(this, "Managed mods • yours / theirs", review.toString());
    else
        reviewJob(review.toObject(), path);
}
void reviewJob(Obj review, Str path = {}) {
    if (shareBusy())
        return;
    auto j = review["job"].toObject();
    auto doc = j["doc"].toObject();
    auto name = j["name"].toString();
    bool settings = j["settings"].toBool();
    bool complete = review["missing"].toArray().isEmpty(),
         configs = !doc["settings"].toObject().isEmpty();
    if (complete && !configs && doc["format"].toInt(1) == 1) {
        bool ok;
        name = QInputDialog::getText(this, "Import", "New profile name", QLineEdit::Normal, name, &ok);
        if (!ok)
            return;
    } else {
        Str warning =
            "Only accept trusted profiles and sources. Mods run with your permissions. Versions and "
            "settings are shared across profiles. Missing mods keep this import pending.";
        if (!doc["mods"].toObject().isEmpty() && !state["loader"].toBool())
            warning += " The bundled BepInEx loader will be installed.";
        if (!shareDialog("Import profile", warning, review["lines"].toArray(),
                         complete ? "Import & activate" : "Start import",
                         configs ? "Apply shared settings and replace matching config files" : "",
                         settings, &name))
            return;
    }
    j["name"] = name;
    j["settings"] = settings;
    background({{"op", "activate"}, {"job", j}, {"path", path}, {"embedded", review["embedded"]}},
               [this](QJsonValue result) {
                   navigate("Profiles");
                   QStringList issues;
                   for (QJsonValue item : result["missing"].toArray())
                       issues << item["text"].toString();
                   if (!issues.isEmpty())
                       QMessageBox::information(this, "Profile pending",
                           "Your active profile is unchanged. Retry or add the matching ZIPs.\n\n" +
                           issues.mid(0, 10).join("\n"));
               });
    setWindowTitle("BeastManager — Downloading profile mods…");
}
void addShared(Obj job, QStringList paths = {}) {
    if (shareBusy())
        return;
    if (paths.isEmpty())
        paths = QFileDialog::getOpenFileNames(this, "Add missing mods or bundle", root, "ZIP (*.zip *.ZIP)");
    if (paths.isEmpty())
        return;
    auto result = call({{"op", "batch"}, {"job", job}, {"paths", Array::fromStringList(paths)}});
    navigate("Profiles");
    QStringList errors;
    for (auto e : result["errors"].toArray())
        errors << e.toString();
    if (!errors.isEmpty())
        QMessageBox::warning(this, "Skipped packages", errors.mid(0, 10).join("\n"));
    if (result["review"]["missing"].toArray().isEmpty())
        reviewJob(result["review"].toObject());
}
void pending() {
    for (QJsonValue r : call({{"op", "pending"}}).toArray()) {
        auto j = r["job"].toObject();
        auto missing = r["missing"].toArray();
        auto l = panel();
        row(l, {label(j["name"].toString(), 17, "#f6f2fa", true), nullptr,
                label(!missing.isEmpty()
                          ? Str::number(missing.size()) + " missing"
                          : Str(j.contains("failure") ? "Needs attention" : "Ready to activate"),
                      13, "#ffc781")});
        for (QJsonValue item : missing) {
            divider(l);
            auto info = label(item["text"].toString(), 13, "#cec5dc", false, true);
            auto url = item["url"].toString();
            if (url.isEmpty())
                l->addWidget(info);
            else
                row(l, {info, nullptr,
                        btn("Nexus Mods ↗", [url] { QDesktopServices::openUrl(QUrl(url)); })});
        }
        if (j.contains("failure"))
            l->addWidget(label(j["failure"].toString(), 13, "#ffc781", false, true));
        auto actions = row(
            l, {btn("Discard",
                    [this, j] {
                        if (ask("Discard this pending profile? Installed mods will stay in place.")) {
                            call({{"op", "discard"}, {"job", j}});
                            draw();
                        }
                    }),
                nullptr});
        if (r["invalid"].toBool())
            continue;
        if (!missing.isEmpty())
            actions->addWidget(btn("Add ZIPs", [this, j] { addShared(j); }));
        actions->addWidget(btn(
            missing.isEmpty() ? "Review & activate" : "Review & retry",
            [this, r] { reviewJob(r.toObject()); }, "primary"));
    }
}
