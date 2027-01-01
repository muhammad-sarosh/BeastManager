void checkUpdates(bool automatic) {
    background(
        {{"op", "check"}},
        [this, automatic](QJsonValue v) {
            auto next = v["updates"].toObject();
            auto ver = v["manager"]["version"].toString();
            bool changed = ver != managerUpdate || (page == "Library" && next != updates);
            updates = next;
            managerUpdate = ver;
            if (changed && !editing)
                draw();
            if (!automatic) {
                QStringList lines;
                lines << (ver.isEmpty() ? "Installed BeastManager v" + state["version"].toString()
                                        : "BeastManager v" + ver + " available")
                      << "Mod updates available: " + Str::number(updates.size());
                for (auto e : v["errors"].toArray())
                    lines << e.toString();
                QMessageBox::information(this, "Updates", lines.join("\n"));
            }
        },
        automatic);
}
void installUpdates(Array releases) {
    if (busy)
        return;
    QStringList lines;
    for (QJsonValue r : releases)
        lines << r["id"].toString() + " → " + r["version"].toString() + "   (" +
                     QUrl(r["url"].toString()).host() + ")";
    if (!ask("Update across all profiles?\n\n" + lines.join("\n")))
        return;
    background({{"op", "update"}, {"releases", releases}}, [this, releases](QJsonValue) {
        for (QJsonValue r : releases)
            updates.remove(r["id"].toString());
        draw();
    });
}
void upgrade() {
    if (busy || QMessageBox::question(this, "Update BeastManager",
                                      "Download and install BeastManager v" + managerUpdate +
                                          "? BeastManager will restart automatically. Your mods and "
                                          "profiles will stay in place.") != QMessageBox::Yes)
        return;
    background({{"op", "prepare"}, {"version", managerUpdate}}, [this](QJsonValue v) {
        appLock->unlock();
        try {
            call({{"op", "install"}, {"stage", v}});
        } catch (...) {
            appLock->tryLock(5000);
            throw;
        }
        close();
    });
    setWindowTitle("BeastManager — Updating…");
    upgradeButton->setText("Connecting…");
    auto timer = new QTimer(upgradeButton);
    connect(timer, &QTimer::timeout, this, [this, timer] {
        if (!writePending) {
            timer->stop();
            timer->deleteLater();
            if (upgradeButton)
                upgradeButton->setText("Update to v" + managerUpdate);
            return;
        }
        auto percent = update_progress();
        if (percent >= 0)
            upgradeButton->setText(percent > 100 ? Str("Preparing restart…")
                                                 : Str("Downloading %1%").arg(percent));
    });
    timer->start(80);
}
