import { useEffect, useState } from "react";
import { api, type ContainerEngine } from "../../lib/ipc";
import { set } from "../../lib/store";
import { attempt, notify } from "../../lib/actions";
import { Button, Check, Dialog } from "../../ui";
import { useT } from "../../lib/i18n";
import { splitCommand } from "./containers";

export interface NewContainerData { engines: ContainerEngine[]; engine?: string; onCreated?: () => void }

const close = () => set({ dialog: null });
const lines = (s: string) => s.split(/[\n,]/).map((x) => x.trim()).filter(Boolean);

/** Services › New Container: `docker run -d` (or `create`) with ports, env and volumes. */
export function NewContainerDialog({ data }: { data: NewContainerData }) {
  const t = useT();
  const running = data.engines.filter((e) => e.running);
  const [engine, setEngine] = useState(data.engine && running.some((e) => e.id === data.engine) ? data.engine : running[0]?.id ?? "");
  const [images, setImages] = useState<string[]>([]);
  const [image, setImage] = useState("");
  const [name, setName] = useState("");
  const [ports, setPorts] = useState("");
  const [env, setEnv] = useState("");
  const [volumes, setVolumes] = useState("");
  const [command, setCommand] = useState("");
  const [start, setStart] = useState(true);
  const [restart, setRestart] = useState(false);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (engine) api.dockerImages(engine).then(setImages, () => setImages([]));
  }, [engine]);

  const go = async () => {
    setBusy(true);
    const id = await attempt(
      () => api.dockerCreate(engine, { image: image.trim(), name: name.trim(), ports: lines(ports), env: env.split("\n").map((x) => x.trim()).filter(Boolean), volumes: lines(volumes), command: splitCommand(command), restart, start }),
      "Can't create the container",
    );
    setBusy(false);
    if (id === undefined) return;
    close();
    notify("success", start ? t("Container started") : t("Container created"), `${name.trim() || id} · ${image.trim()}`);
    data.onCreated?.();
  };

  return (
    <Dialog title={t("New Container")} onClose={close} width={600}
      footer={<><Button onClick={close}>{t("Cancel")}</Button><Button variant="primary" disabled={!engine || !image.trim() || busy} onClick={go}>{busy ? t("Pulling and starting…") : start ? t("Run") : t("Create")}</Button></>}>
      <div className="form-grid">
        <label>{t("Engine")}</label>
        <select className="select" value={engine} onChange={(e) => setEngine(e.target.value)}>
          {running.map((e) => <option key={e.id} value={e.id}>{e.name}</option>)}
        </select>
        <label>{t("Image")}</label>
        <input className="field" autoFocus list="hearth-images" value={image} onChange={(e) => setImage(e.target.value)} placeholder="postgres:17" />
        <datalist id="hearth-images">{images.map((i) => <option key={i} value={i} />)}</datalist>
        <label>{t("Name")}</label>
        <input className="field" value={name} onChange={(e) => setName(e.target.value)} placeholder={t("optional")} />
        <label>{t("Ports")}</label>
        <input className="field" value={ports} onChange={(e) => setPorts(e.target.value)} placeholder="5432:5432, 8080:80" />
        <label style={{ alignSelf: "start", paddingTop: 6 }}>{t("Environment")}</label>
        <textarea className="field mono" rows={3} value={env} onChange={(e) => setEnv(e.target.value)} placeholder={"POSTGRES_PASSWORD=secret\nTZ=Europe/Berlin"} />
        <label>{t("Volumes")}</label>
        <input className="field" value={volumes} onChange={(e) => setVolumes(e.target.value)} placeholder="pgdata:/var/lib/postgresql/data, ~/data:/data:ro" />
        <label>{t("Command")}</label>
        <input className="field mono" value={command} onChange={(e) => setCommand(e.target.value)} placeholder={t("optional, overrides the image's command")} />
        <span />
        <div className="row" style={{ gap: 16 }}>
          <Check on={start} onChange={setStart} label={t("Start right away")} />
          <Check on={restart} onChange={setRestart} label={t("Restart automatically")} />
        </div>
      </div>
      <div className="small subtle">{t("Missing images are pulled first; that can take a moment.")}</div>
    </Dialog>
  );
}
