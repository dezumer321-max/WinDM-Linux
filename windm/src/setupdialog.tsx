// First-run Linux environment setup assistant.
// Matches WinDM's native Animate UI / Fluent dialog design. Shows detected distro,
// required vs. recommended items, lets the user toggle what to install, and runs
// managed downloads (no root) + a single pkexec prompt for system packages.
import { useEffect, useMemo, useState } from "react";
import { Text } from "@fluentui/react-components";
import { api, SetupItem, SetupReport } from "./api";
import { Dialog } from "./ui/Dialog";
import { Button } from "./ui/Button";
import { Checkbox } from "./ui/Toggles";
import { Note } from "./ui/Window";
import { Spinner } from "./ui/Spinner";
import { Grow } from "./ui/Card";
import { I } from "./icons";
import { c } from "./theme";

export function SetupDialog({
  open,
  initialReport,
  onClose,
  onUpdated,
}: {
  open: boolean;
  initialReport?: SetupReport | null;
  onClose: () => void;
  onUpdated?: () => void;
}) {
  const [report, setReport] = useState<SetupReport | null>(initialReport ?? null);
  const [selected, setSelected] = useState<Record<string, boolean>>({});
  const [loading, setLoading] = useState(!initialReport);
  const [installing, setInstalling] = useState(false);
  const [errors, setErrors] = useState<string[]>([]);
  const [note, setNote] = useState("");
  const [copied, setCopied] = useState(false);

  const seedSelection = (r: SetupReport) => {
    const next: Record<string, boolean> = {};
    for (const item of r.items) {
      if (!item.installed && item.canAutoInstall) {
        // Pre-select all required items and recommended items by default (user can uncheck).
        next[item.id] = true;
      }
    }
    setSelected(next);
  };

  useEffect(() => {
    if (!open) return;
    setErrors([]);
    setNote("");
    if (initialReport) {
      setReport(initialReport);
      seedSelection(initialReport);
      setLoading(false);
      return;
    }
    setLoading(true);
    api
      .linuxSetupStatus()
      .then((r) => {
        setReport(r);
        seedSelection(r);
      })
      .catch((e) => setErrors([String(e)]))
      .finally(() => setLoading(false));
  }, [open, initialReport]);

  const requiredItems = useMemo(() => report?.items.filter((i) => i.level === "required") ?? [], [report]);
  const recommendedItems = useMemo(() => report?.items.filter((i) => i.level === "recommended") ?? [], [report]);
  const missingItems = useMemo(() => report?.items.filter((i) => !i.installed) ?? [], [report]);
  const selectedIds = useMemo(() => Object.entries(selected).filter(([, on]) => on).map(([id]) => id), [selected]);
  const selectedSystemPkgs = useMemo(() => {
    if (!report) return [];
    return report.items.filter((i) => !i.installed && i.kind === "system" && selected[i.id] && i.package).map((i) => i.package!);
  }, [report, selected]);

  const previewCmd = useMemo(() => {
    if (!report?.packageManager || selectedSystemPkgs.length === 0) return null;
    const prefix =
      report.packageManager === "pacman"
        ? "sudo pacman -S --noconfirm --needed"
        : report.packageManager === "zypper"
          ? "sudo zypper --non-interactive install"
          : `sudo ${report.packageManager} install -y`;
    return `${prefix} ${selectedSystemPkgs.join(" ")}`;
  }, [report, selectedSystemPkgs]);

  const finish = async (markDone: boolean) => {
    if (markDone) {
      await api.linuxSetupDone(true).catch(() => {});
    }
    onClose();
  };

  const installSelected = async () => {
    if (!selectedIds.length) return;
    setInstalling(true);
    setErrors([]);
    setNote("");
    try {
      const res = await api.linuxSetupInstall(selectedIds);
      setReport(res.report);
      seedSelection(res.report);
      setErrors(res.errors);
      if (res.errors.length === 0) {
        const allDone = res.report.items.every((i) => i.installed);
        if (allDone) {
          await api.linuxSetupDone(true).catch(() => {});
        }
        setNote(allDone ? "Everything is installed and ready to use." : `Installed ${res.installedIds.length} item(s).`);
      }
      onUpdated?.();
    } catch (e) {
      setErrors([String(e)]);
    } finally {
      setInstalling(false);
    }
  };

  const renderRow = (item: SetupItem) => {
    const toggleable = !item.installed && item.canAutoInstall && !installing;
    return (
      <div
        key={item.id}
        style={{
          display: "flex",
          alignItems: "flex-start",
          gap: 10,
          padding: "8px 10px",
          borderRadius: 8,
          backgroundColor: c.field,
        }}
      >
        <div style={{ paddingTop: 2, width: 20, display: "flex", justifyContent: "center", flexShrink: 0 }}>
          {item.installed ? (
            <span style={{ color: c.success, fontWeight: 700, fontSize: 13 }} aria-label="Installed">
              ✓
            </span>
          ) : (
            <Checkbox
              checked={!!selected[item.id]}
              disabled={!toggleable}
              onChange={(_, d) => setSelected((prev) => ({ ...prev, [item.id]: !!d.checked }))}
              aria-label={`Install ${item.name}`}
            />
          )}
        </div>
        <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", gap: 2 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            <Text weight="semibold" size={300}>
              {item.name}
            </Text>
            <span
              style={{
                fontSize: 11,
                lineHeight: "16px",
                padding: "0 6px",
                borderRadius: 99,
                color: item.installed ? c.success : item.level === "required" ? c.critical : c.text2,
                backgroundColor: c.hover,
              }}
            >
              {item.installed ? "Installed" : item.level === "required" ? "Required" : "Recommended"}
            </span>
            {!item.installed && item.kind === "managed" && (
              <span style={{ fontSize: 11, color: c.text3 }}>No password needed</span>
            )}
            {!item.installed && item.kind === "system" && item.package && (
              <code style={{ fontSize: 11, color: c.text3 }}>{item.package}</code>
            )}
          </div>
          <span style={{ fontSize: 12, lineHeight: "16px", color: c.text2 }}>{item.description}</span>
        </div>
      </div>
    );
  };

  const allInstalled = !!report && missingItems.length === 0;

  return (
    <Dialog
      open={open}
      onClose={() => void finish(false)}
      title="WinDM Linux Setup"
      width={600}
      footer={
        <>
          <Button look="subtle" disabled={installing} onClick={() => void finish(true)}>
            {allInstalled ? "Close" : "Don't ask again"}
          </Button>
          <Grow />
          {!allInstalled && (
            <Button look="subtle" disabled={installing} onClick={() => void finish(false)}>
              Later
            </Button>
          )}
          {!allInstalled && selectedIds.length > 0 && (
            <Button
              look="primary"
              disabled={installing}
              icon={installing ? <Spinner size="extra-tiny" /> : <I.Download size={14} />}
              onClick={() => void installSelected()}
            >
              {installing ? "Installing…" : `Install selected (${selectedIds.length})`}
            </Button>
          )}
          {allInstalled && (
            <Button look="primary" onClick={() => void finish(true)}>
              Done
            </Button>
          )}
        </>
      }
    >
      {loading || !report ? (
        <div style={{ padding: "24px 0", display: "flex", justifyContent: "center" }}>
          <Spinner size="small" label="Checking your Linux system…" labelPosition="after" />
        </div>
      ) : (
        <>
          <Note tone={allInstalled ? "info" : "warning"}>
            Detected <strong>{report.distro}</strong> ({report.arch}, {report.session.toUpperCase()}
            {report.packageManager ? `, ${report.packageManager}` : ""}).{" "}
            {allInstalled
              ? "All required and recommended components are ready."
              : "Review the items below and click Install selected to finish setting up WinDM."}
          </Note>

          {requiredItems.length > 0 && (
            <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
              <Text size={200} weight="semibold" style={{ color: c.text2 }}>
                Required
              </Text>
              {requiredItems.map(renderRow)}
            </div>
          )}

          {recommendedItems.length > 0 && (
            <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
              <Text size={200} weight="semibold" style={{ color: c.text2 }}>
                Recommended
              </Text>
              {recommendedItems.map(renderRow)}
            </div>
          )}

          {previewCmd && (
            <div style={{ display: "flex", alignItems: "center", gap: 8, padding: "8px 10px", borderRadius: 8, backgroundColor: c.infoPanel }}>
              <code style={{ flex: 1, fontSize: 12, color: c.text2, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }} title={previewCmd}>
                {previewCmd}
              </code>
              <Button
                look="subtle"
                onClick={() => {
                  navigator.clipboard.writeText(previewCmd).then(() => {
                    setCopied(true);
                    setTimeout(() => setCopied(false), 1500);
                  }).catch(() => {});
                }}
              >
                {copied ? "Copied" : "Copy"}
              </Button>
            </div>
          )}

          {note && <Note tone="info">{note}</Note>}
          {errors.map((err, i) => (
            <Note key={i} tone="warning">
              {err}
            </Note>
          ))}
        </>
      )}
    </Dialog>
  );
}
