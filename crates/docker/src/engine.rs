//! Действия с контейнерами через Docker Engine API.

use std::{
    collections::HashMap,
    path::Path,
    time::{Duration, Instant},
};

use bollard::{
    Docker,
    container::LogOutput,
    exec::{CreateExecOptions, StartExecOptions, StartExecResults},
    models::{
        ContainerCreateBody, ContainerInspectResponse, EndpointSettings, HealthConfig, HealthStatusEnum, HostConfig, Mount, MountType,
        NetworkCreateRequest, NetworkingConfig, PortBinding, RestartPolicy, RestartPolicyNameEnum, VolumeCreateRequest,
    },
    query_parameters::{
        CreateContainerOptions, CreateImageOptions, InspectContainerOptions, InspectImageOptions, LogsOptions, RemoveContainerOptions,
        RenameContainerOptions, RestartContainerOptions, StartContainerOptions, StatsOptions, StopContainerOptions, WaitContainerOptions,
    },
};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::{
    OWNER, ROLE, Result, Trouble,
    stack::{APP, DB, Part as Spec, Stack},
};

/// Дольше первый запуск не идёт: база создаётся за секунды, миграции большой медиатеки — за минуты
const START: Duration = Duration::from_secs(300);
const STEADY: Duration = Duration::from_secs(3);
const STOP_SECS: i32 = 40;
const NO_IMAGE_OPTIONS: Option<InspectImageOptions> = None;

#[derive(Clone)]
pub struct Engine {
    docker: Docker,
    /// Сеть, в которой живёт сам Хаб: через неё он ходит к сервисам по именам контейнеров
    hub_network: Option<String>,
    traefik: Option<Traefik>,
}
#[derive(Clone, Debug)]
pub struct Traefik {
    pub network: String,
    pub resolver: String,
}

/// Чем занята установка или обновление. Порядок — тот, в котором шаги видит человек.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Backup,
    Download,
    Restart,
    Check,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub parts: Vec<Part>,
    /// Доля всех ядер, `0..1`
    pub cpu: f64,
    pub memory_bytes: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub role: String,
    pub running: bool,
    /// `None` — у контейнера нет проверки
    pub healthy: Option<bool>,
    /// RFC 3339
    pub started_at: Option<String>,
}

fn gone(e: &bollard::errors::Error) -> bool {
    matches!(e, bollard::errors::Error::DockerResponseServerError { status_code: 404, .. })
}
fn old(name: &str) -> String {
    format!("{name}-old")
}

impl Engine {
    /// Подключается к сокету и сразу проверяет, что Docker отвечает.
    pub async fn connect(socket: Option<&str>, hub_network: Option<String>, traefik: Option<Traefik>) -> Result<Self> {
        let docker = match socket {
            Some(path) => Docker::connect_with_unix(path, 120, bollard::API_DEFAULT_VERSION),
            None => Docker::connect_with_local_defaults(),
        };
        let docker = docker.map_err(|_| Trouble::NoDocker)?;
        let docker = tokio::time::timeout(Duration::from_secs(5), docker.negotiate_version()).await;
        let docker = docker.map_err(|_| Trouble::NoDocker)?.map_err(|_| Trouble::NoDocker)?;
        Ok(Self { docker, hub_network, traefik })
    }

    /// Хаб сам в контейнере и ходит к сервисам по внутренней сети.
    pub fn inside(&self) -> bool {
        self.hub_network.is_some()
    }

    // ─── Установка, обновление, перезапуск ───

    /// Не вышло — контейнеры убираются, чтобы установку можно было повторить. Тома остаются: в них мог быть прежний сервис.
    pub async fn install(&self, s: &Stack, on: impl FnMut(Step) + Send) -> Result<()> {
        let state = self.inspect(&s.container(APP)).await?.and_then(|c| c.state).unwrap_or_default();
        let healthy = matches!(state.health.and_then(|h| h.status), None | Some(HealthStatusEnum::NONE | HealthStatusEnum::HEALTHY));
        if state.running.unwrap_or(false) && !state.restarting.unwrap_or(false) && healthy {
            return Err(Trouble::Exists);
        }
        let done = self.put_up(s, on).await;
        if done.is_err()
            && let Err(e) = self.uninstall(s).await
        {
            tracing::warn!(service = s.slug, error = %e, "cannot clean up after a failed install");
        }
        done
    }
    async fn put_up(&self, s: &Stack, mut on: impl FnMut(Step) + Send) -> Result<()> {
        on(Step::Download);
        for p in &s.parts {
            self.pull(&p.image).await?;
        }
        on(Step::Restart);
        self.network(&s.slug).await?;
        for p in &s.parts {
            // Остаток прошлой неудачной установки: данные в томах, поэтому контейнер можно убрать
            self.remove(&s.container(p.role)).await?;
            self.create(s, p).await?;
        }
        on(Step::Check);
        self.wait(s, &s.parts.iter().collect::<Vec<_>>()).await
    }

    /// Обновляет сервис. База копируется до того, как новая версия её тронет; не запустилась новая — возвращаются и
    /// прежняя версия, и прежняя база.
    pub async fn update(&self, s: &Stack, dump: &Path, mut on: impl FnMut(Step) + Send) -> Result<()> {
        let ours: Vec<&Spec> = s.parts.iter().filter(|p| p.ours).collect();
        on(Step::Download);
        for p in &ours {
            self.pull(&p.image).await?;
        }
        on(Step::Backup);
        // Останавливаем до копии: иначе всё, что записано между копией и обновлением, при откате пропадёт
        for p in &ours {
            self.stop_container(&s.container(p.role)).await?;
        }
        if let Err(e) = self.dump(s, dump).await {
            self.start(s).await?;
            return Err(e);
        }
        on(Step::Restart);
        let result = async {
            for p in &ours {
                let name = s.container(p.role);
                self.remove(&old(&name)).await?;
                if self.inspect(&name).await?.is_some() {
                    self.docker.rename_container(&name, RenameContainerOptions { name: old(&name) }).await?;
                }
                self.create(s, p).await?;
            }
            on(Step::Check);
            self.wait(s, &ours).await
        }
        .await;
        match result {
            Ok(()) => {
                for p in &ours {
                    self.remove(&old(&s.container(p.role))).await?;
                }
                Ok(())
            }
            Err(e) => {
                tracing::warn!(service = %s.slug, error = %e, "update failed, going back to the previous version");
                self.roll_back(s, &ours, dump).await?;
                Err(e)
            }
        }
    }
    async fn roll_back(&self, s: &Stack, ours: &[&Spec], dump: &Path) -> Result<()> {
        for p in ours {
            let name = s.container(p.role);
            if self.inspect(&old(&name)).await?.is_some() {
                self.remove(&name).await?;
                self.docker.rename_container(&old(&name), RenameContainerOptions { name }).await?;
            }
        }
        self.restore(s, dump).await?;
        self.start(s).await
    }

    /// Пересоздаёт контейнеры с тем, что сейчас в `.env`, на прежних образах.
    pub async fn restart(&self, s: &Stack) -> Result<()> {
        let ours: Vec<&Spec> = s.parts.iter().filter(|p| p.ours).collect();
        for p in &ours {
            let name = s.container(p.role);
            self.stop_container(&name).await?;
            self.remove(&name).await?;
        }
        self.start_container(&s.container("db")).await?;
        for p in &ours {
            self.create(s, p).await?;
        }
        self.wait(s, &ours).await
    }
    pub async fn stop(&self, s: &Stack) -> Result<()> {
        // Базу последней: приложения дописывают в неё, пока останавливаются
        let (ours, others): (Vec<&Spec>, Vec<&Spec>) = s.parts.iter().partition(|p| p.role != DB);
        for group in [ours, others] {
            futures_util::future::try_join_all(group.iter().map(|p| self.stop_container_of(s, p.role))).await?;
        }
        Ok(())
    }
    async fn stop_container_of(&self, s: &Stack, role: &str) -> Result<()> {
        self.stop_container(&s.container(role)).await
    }
    pub async fn start(&self, s: &Stack) -> Result<()> {
        for p in &s.parts {
            self.start_container(&s.container(p.role)).await?;
        }
        Ok(())
    }
    /// Убирает контейнеры и сеть. Тома с данными остаются: их удаляет только сам человек.
    pub async fn uninstall(&self, s: &Stack) -> Result<()> {
        self.stop(s).await?;
        for p in s.parts.iter().rev() {
            self.remove(&s.container(p.role)).await?;
        }
        match self.docker.remove_network(&network(&s.slug)).await {
            Err(e) if !gone(&e) => Err(e.into()),
            _ => Ok(()),
        }
    }

    // ─── Копии базы ───

    /// Полная копия базы в формате `pg_dump -Fc`. Файл получает имя, только когда дописан до конца.
    pub async fn dump(&self, s: &Stack, to: &Path) -> Result<u64> {
        let part = to.with_extension("part");
        if let Some(dir) = to.parent() {
            tokio::fs::create_dir_all(dir).await?;
        }
        let mut open = tokio::fs::OpenOptions::new();
        open.write(true).create(true).truncate(true);
        #[cfg(unix)]
        open.mode(0o600);
        let mut file = open.open(&part).await?;
        let cmd = ["pg_dump", "-h", "127.0.0.1", "-U", s.database, "-Fc", s.database];
        let done = self.exec(s, &cmd, None, &mut file).await;
        file.flush().await?;
        file.sync_all().await?;
        match done {
            Ok(size) if size > 0 => {
                tokio::fs::rename(&part, to).await?;
                Ok(size)
            }
            done => {
                let _ = tokio::fs::remove_file(&part).await;
                done?;
                Err(Trouble::Dump("база ответила пустой копией".into()))
            }
        }
    }
    /// Возвращает базу из копии: старая удаляется целиком. Сервис в это время должен стоять.
    pub async fn restore(&self, s: &Stack, from: &Path) -> Result<()> {
        let mut quiet = tokio::io::sink();
        self.exec(
            s,
            &["dropdb", "-h", "127.0.0.1", "-U", s.database, "--maintenance-db=postgres", "--force", "--if-exists", s.database],
            None,
            &mut quiet,
        )
        .await?;
        self.exec(s, &["createdb", "-h", "127.0.0.1", "-U", s.database, "--maintenance-db=postgres", s.database], None, &mut quiet).await?;
        let file = tokio::fs::File::open(from).await?;
        self.exec(
            s,
            &["pg_restore", "-h", "127.0.0.1", "-U", s.database, "-d", s.database, "--no-owner", "--exit-on-error"],
            Some(file),
            &mut quiet,
        )
        .await?;
        Ok(())
    }

    /// Запускает команду в контейнере базы. Возвращает, сколько она написала.
    async fn exec(
        &self,
        s: &Stack,
        cmd: &[&str],
        input: Option<tokio::fs::File>,
        out: &mut (impl tokio::io::AsyncWrite + Send + Unpin),
    ) -> Result<u64> {
        let exec = self
            .docker
            .create_exec(
                &s.container("db"),
                CreateExecOptions {
                    cmd: Some(cmd.to_vec()),
                    attach_stdin: Some(input.is_some()),
                    attach_stdout: Some(true),
                    attach_stderr: Some(true),
                    ..Default::default()
                },
            )
            .await?;
        let start = StartExecOptions { detach: false, tty: false, output_capacity: Some(256 << 10) };
        let StartExecResults::Attached { mut output, input: mut stdin } = self.docker.start_exec(&exec.id, Some(start)).await? else {
            return Err(Trouble::Dump("Docker не отдал вывод команды".into()));
        };
        let feed = async {
            if let Some(mut file) = input {
                let mut buf = vec![0; 256 << 10];
                loop {
                    let n = file.read(&mut buf).await?;
                    if n == 0 {
                        break;
                    }
                    stdin.write_all(&buf[..n]).await?;
                }
                stdin.shutdown().await?;
            }
            Ok::<_, std::io::Error>(())
        };
        let mut errors = String::new();
        let mut size = 0;
        let read = async {
            while let Some(message) = output.next().await {
                match message? {
                    LogOutput::StdOut { message } | LogOutput::Console { message } => {
                        size += message.len() as u64;
                        out.write_all(&message).await?;
                    }
                    LogOutput::StdErr { message } => errors.push_str(&String::from_utf8_lossy(&message)),
                    LogOutput::StdIn { .. } => {}
                }
            }
            Ok::<_, Trouble>(())
        };
        let (fed, seen) = tokio::join!(feed, read);
        seen?;
        let code = self.docker.inspect_exec(&exec.id).await?.exit_code;
        if code != Some(0) {
            let last = errors.lines().rfind(|l| !l.trim().is_empty()).unwrap_or("команда не удалась");
            return Err(Trouble::Dump(last.chars().take(300).collect()));
        }
        fed?;
        Ok(size)
    }

    // ─── Наблюдение ───

    pub async fn status(&self, s: &Stack) -> Result<Status> {
        // Docker меряет процессор секунду на контейнер, поэтому спрашиваем про все сразу
        let parts = futures_util::future::try_join_all(s.parts.iter().map(|p| self.part(s.container(p.role), p.role))).await?;
        let mut out = Status::default();
        for (part, cpu, memory) in parts {
            out.parts.push(part);
            out.cpu += cpu;
            out.memory_bytes += memory;
        }
        Ok(out)
    }

    /// Контейнер, его доля процессора и память
    async fn part(&self, name: String, role: &str) -> Result<(Part, f64, u64)> {
        let Some(c) = self.inspect(&name).await? else {
            return Ok((Part { role: role.into(), running: false, healthy: None, started_at: None }, 0.0, 0));
        };
        let state = c.state.unwrap_or_default();
        let running = state.running.unwrap_or(false);
        let healthy = match state.health.and_then(|h| h.status) {
            Some(HealthStatusEnum::HEALTHY) => Some(true),
            Some(HealthStatusEnum::UNHEALTHY) => Some(false),
            _ => None,
        };
        let part = Part { role: role.into(), running, healthy, started_at: state.started_at.map(|t| t.to_string()) };
        if !running {
            return Ok((part, 0.0, 0));
        }
        let options = StatsOptions { stream: false, one_shot: false };
        let Some(Ok(stats)) = self.docker.stats(&name, Some(options)).next().await else { return Ok((part, 0.0, 0)) };
        let (now, before) = (stats.cpu_stats.unwrap_or_default(), stats.precpu_stats.unwrap_or_default());
        let total = |c: &bollard::models::ContainerCpuStats| c.cpu_usage.as_ref().and_then(|u| u.total_usage).unwrap_or(0);
        let own = total(&now).saturating_sub(total(&before)) as f64;
        let all = now.system_cpu_usage.unwrap_or(0).saturating_sub(before.system_cpu_usage.unwrap_or(0)) as f64;
        let memory = stats.memory_stats.unwrap_or_default();
        // Файловый кэш — не память программы: её отдадут по первому требованию
        let cache = memory.stats.as_ref().and_then(|s| s.get("inactive_file").copied()).unwrap_or(0);
        Ok((part, if all > 0.0 { own / all } else { 0.0 }, memory.usage.unwrap_or(0).saturating_sub(cache)))
    }

    /// Вышел ли образ новее того, на котором сервис работает. Сам образ не скачивается.
    pub async fn newer(&self, s: &Stack) -> Result<bool> {
        let Some(app) = s.app() else { return Ok(false) };
        let Some(c) = self.inspect(&s.container(app.role)).await? else { return Ok(false) };
        let Some(id) = c.image else { return Ok(false) };
        let known = self.docker.inspect_image(&id, NO_IMAGE_OPTIONS).await?.repo_digests.unwrap_or_default();
        let latest = self.docker.inspect_registry_image(&app.image, None).await?;
        let Some(digest) = latest.descriptor.digest else { return Ok(false) };
        Ok(!known.is_empty() && !known.iter().any(|d| d.ends_with(&digest)))
    }

    // ─── Кирпичики ───

    async fn inspect(&self, name: &str) -> Result<Option<ContainerInspectResponse>> {
        match self.docker.inspect_container(name, None::<InspectContainerOptions>).await {
            Ok(c) => Ok(Some(c)),
            Err(e) if gone(&e) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
    async fn pull(&self, image: &str) -> Result<()> {
        let (from, tag) = image.rsplit_once(':').unwrap_or((image, "latest"));
        let options = CreateImageOptions { from_image: Some(from.into()), tag: Some(tag.into()), ..Default::default() };
        let mut progress = self.docker.create_image(Some(options), None, None);
        while let Some(step) = progress.next().await {
            if let Err(e) = step {
                // Уже скачанный образ годится и без интернета
                if self.docker.inspect_image(image, NO_IMAGE_OPTIONS).await.is_ok() {
                    tracing::warn!(image, error = %e, "cannot refresh the image, using the local one");
                    return Ok(());
                }
                return Err(Trouble::Image { image: image.into(), cause: e.to_string() });
            }
        }
        Ok(())
    }
    async fn network(&self, slug: &str) -> Result<()> {
        let name = network(slug);
        match self.docker.inspect_network(&name, None).await {
            Ok(_) => Ok(()),
            Err(e) if gone(&e) => {
                let labels = Some(HashMap::from([(OWNER.into(), slug.into())]));
                self.docker.create_network(NetworkCreateRequest { name, labels, ..Default::default() }).await?;
                Ok(())
            }
            Err(e) => Err(e.into()),
        }
    }
    async fn create(&self, s: &Stack, p: &Spec) -> Result<()> {
        let name = s.container(p.role);
        let mut labels = HashMap::from([
            (OWNER.to_string(), s.slug.clone()),
            (ROLE.to_string(), p.role.to_string()),
            // По этим меткам Docker Desktop и Portainer показывают части сервиса вместе
            ("com.docker.compose.project".into(), format!("daly-{}", s.slug)),
            ("com.docker.compose.service".into(), p.role.into()),
        ]);
        let mut mounts = Vec::new();
        for (volume, target) in &p.volumes {
            let volume = format!("daly-{}-{volume}", s.slug);
            let labels = Some(HashMap::from([(OWNER.into(), s.slug.clone())]));
            self.docker.create_volume(VolumeCreateRequest { name: Some(volume.clone()), labels, ..Default::default() }).await?;
            mounts.push(Mount { typ: Some(MountType::VOLUME), source: Some(volume), target: Some((*target).into()), ..Default::default() });
        }
        for (from, target, read_only) in &p.folders {
            mounts.push(Mount {
                typ: Some(MountType::BIND),
                source: Some(from.clone()),
                target: Some((*target).into()),
                read_only: Some(*read_only),
                ..Default::default()
            });
        }
        let mut ports = None;
        if let Some(inner) = p.port {
            let host_ip = if s.open { "0.0.0.0" } else { "127.0.0.1" };
            let bind = PortBinding { host_ip: Some(host_ip.into()), host_port: Some(s.port.to_string()) };
            ports = Some((format!("{inner}/tcp"), bind));
            if let (Some(t), Some(host)) = (&self.traefik, &s.host) {
                let router = format!("daly-{}", s.slug);
                labels.extend([
                    ("traefik.enable".into(), "true".into()),
                    ("traefik.docker.network".into(), t.network.clone()),
                    (format!("traefik.http.routers.{router}.rule"), format!("Host(`{host}`)")),
                    (format!("traefik.http.routers.{router}.entrypoints"), "websecure".into()),
                    (format!("traefik.http.routers.{router}.tls.certresolver"), t.resolver.clone()),
                    (format!("traefik.http.services.{router}.loadbalancer.server.port"), inner.to_string()),
                ]);
            }
        }
        let second = 1_000_000_000;
        let healthcheck = if p.no_health {
            Some(HealthConfig { test: Some(vec!["NONE".into()]), ..Default::default() })
        } else {
            p.health.clone().map(|test| HealthConfig {
                test: Some(vec!["CMD-SHELL".into(), test]),
                interval: Some(5 * second),
                timeout: Some(5 * second),
                retries: Some(20),
                ..Default::default()
            })
        };
        let body = ContainerCreateBody {
            image: Some(p.image.clone()),
            user: p.user.clone(),
            cmd: (!p.command.is_empty()).then(|| p.command.clone()),
            env: Some(p.env.iter().map(|(k, v)| format!("{k}={v}")).collect()),
            labels: Some(labels),
            exposed_ports: ports.as_ref().map(|(port, _)| vec![port.clone()]),
            healthcheck,
            host_config: Some(HostConfig {
                mounts: Some(mounts),
                port_bindings: ports.map(|(port, bind)| HashMap::from([(port, Some(vec![bind]))])),
                restart_policy: Some(RestartPolicy { name: Some(RestartPolicyNameEnum::UNLESS_STOPPED), maximum_retry_count: None }),
                shm_size: p.shm,
                memory: p.memory,
                nano_cpus: p.cpus.map(|c| (c * 1e9) as i64),
                // Процесс номер один сам решает, слышать ли просьбу остановиться: с init остановка не ждёт все сорок секунд
                init: Some(true),
                ..Default::default()
            }),
            networking_config: Some(NetworkingConfig {
                endpoints_config: Some(HashMap::from([(
                    network(&s.slug),
                    EndpointSettings { aliases: Some(vec![p.role.into()]), ..Default::default() },
                )])),
            }),
            ..Default::default()
        };
        let options = CreateContainerOptions { name: Some(name.clone()), ..Default::default() };
        let mut made = self.docker.create_container(Some(options.clone()), body.clone()).await.map_err(|e| explain(e, s, p));
        if let Err(Trouble::Folder(folder)) = &made {
            self.make_folder(s, folder, p.user.as_deref().unwrap_or("1000:1000")).await?;
            made = self.docker.create_container(Some(options), body).await.map_err(|e| explain(e, s, p));
        }
        made?;
        if p.port.is_some() {
            let extra = [self.hub_network.as_ref(), self.traefik.as_ref().filter(|_| s.host.is_some()).map(|t| &t.network)];
            let mut seen: Vec<&String> = Vec::new();
            for net in extra.into_iter().flatten() {
                if !seen.contains(&net) {
                    seen.push(net);
                    let request = bollard::models::NetworkConnectRequest { container: name.clone(), endpoint_config: None };
                    self.docker.connect_network(net, request).await?;
                }
            }
        }
        self.docker.start_container(&name, None::<StartContainerOptions>).await.map_err(|e| explain(e, s, p))?;
        if p.health.is_some() {
            // Базу ждут остальные части
            self.wait(s, &[p]).await?;
        }
        Ok(())
    }
    /// Создаёт папку, если её ещё нет, а соседняя сверху есть. Глубже не лезем: нет и той — скорее всего, в пути опечатка или
    /// диск не подключён, и файлы легли бы не туда. Делает это контейнер: самому Хабу папки компьютера не видны.
    async fn make_folder(&self, s: &Stack, folder: &str, owner: &str) -> Result<()> {
        let trouble = || Trouble::Folder(folder.into());
        let path = Path::new(folder);
        let (Some(parent), Some(new)) = (path.parent().and_then(Path::to_str), path.file_name().and_then(|n| n.to_str())) else {
            return Err(trouble());
        };
        let Some(db) = s.parts.iter().find(|p| p.role == DB).filter(|_| parent != "/") else { return Err(trouble()) };
        let name = s.container("folder");
        self.remove(&name).await?;
        let mount = Mount { typ: Some(MountType::BIND), source: Some(parent.into()), target: Some("/there".into()), ..Default::default() };
        let body = ContainerCreateBody {
            image: Some(db.image.clone()),
            user: Some("0:0".into()),
            entrypoint: Some(vec!["/bin/sh".into(), "-c".into(), r#"mkdir -p "/there/$1" && chown "$2" "/there/$1""#.into(), "sh".into()]),
            cmd: Some(vec![new.into(), owner.into()]),
            labels: Some(HashMap::from([(OWNER.to_string(), s.slug.clone())])),
            host_config: Some(HostConfig { mounts: Some(vec![mount]), network_mode: Some("none".into()), ..Default::default() }),
            ..Default::default()
        };
        let options = CreateContainerOptions { name: Some(name.clone()), ..Default::default() };
        let run = async {
            self.docker.create_container(Some(options), body).await?;
            self.docker.start_container(&name, None::<StartContainerOptions>).await?;
            self.docker.wait_container(&name, None::<WaitContainerOptions>).next().await.transpose()
        };
        let done = run.await;
        self.remove(&name).await?;
        done.map(|_| ()).map_err(|e| {
            tracing::warn!(folder, error = %e, "cannot make the folder");
            trouble()
        })
    }
    async fn wait(&self, s: &Stack, parts: &[&Spec]) -> Result<()> {
        let till = Instant::now() + START;
        for p in parts {
            let name = s.container(p.role);
            let mut steady: Option<(i64, Instant)> = None;
            loop {
                let state = self.inspect(&name).await?;
                let restarts = state.as_ref().and_then(|c| c.restart_count).unwrap_or(0);
                let state = state.and_then(|c| c.state).unwrap_or_default();
                let running = state.running.unwrap_or(false) && !state.restarting.unwrap_or(false);
                let ready = match state.health.and_then(|h| h.status) {
                    Some(HealthStatusEnum::HEALTHY) => true,
                    // Проверки нет. Падающий контейнер тоже бывает «запущен» долю секунды, поэтому ждём, пока он устоит
                    Some(HealthStatusEnum::NONE) | None if running => match steady {
                        Some((n, since)) if n == restarts => since.elapsed() >= STEADY,
                        _ => {
                            steady = Some((restarts, Instant::now()));
                            false
                        }
                    },
                    _ => {
                        steady = None;
                        false
                    }
                };
                if ready {
                    break;
                }
                if restarts > 3 || Instant::now() > till {
                    return Err(Trouble::Unhealthy { role: p.role.into(), log: self.log(&name).await });
                }
                tokio::time::sleep(Duration::from_millis(700)).await;
            }
        }
        Ok(())
    }
    /// Последние строки журнала — чтобы администратор понял, почему контейнер не поднялся.
    async fn log(&self, name: &str) -> String {
        let options = LogsOptions { stdout: true, stderr: true, tail: "20".into(), ..Default::default() };
        let lines: Vec<_> = self.docker.logs(name, Some(options)).filter_map(async |l| l.ok()).map(|l| l.to_string()).collect().await;
        lines.concat()
    }
    async fn stop_container(&self, name: &str) -> Result<()> {
        match self.docker.stop_container(name, Some(StopContainerOptions { t: Some(STOP_SECS), signal: None })).await {
            Err(e) if !gone(&e) && !matches!(e, bollard::errors::Error::DockerResponseServerError { status_code: 304, .. }) => {
                Err(e.into())
            }
            _ => Ok(()),
        }
    }
    async fn start_container(&self, name: &str) -> Result<()> {
        match self.docker.start_container(name, None::<StartContainerOptions>).await {
            Err(e) if !matches!(e, bollard::errors::Error::DockerResponseServerError { status_code: 304, .. }) => Err(e.into()),
            _ => Ok(()),
        }
    }
    /// Быстрый перезапуск одной части без пересоздания.
    pub async fn bounce(&self, s: &Stack, role: &str) -> Result<()> {
        Ok(self.docker.restart_container(&s.container(role), Some(RestartContainerOptions { t: Some(STOP_SECS), signal: None })).await?)
    }
    async fn remove(&self, name: &str) -> Result<()> {
        match self.docker.remove_container(name, Some(RemoveContainerOptions { force: true, v: false, link: false })).await {
            Err(e) if !gone(&e) => Err(e.into()),
            _ => Ok(()),
        }
    }
}

fn network(slug: &str) -> String {
    format!("daly-{slug}")
}

/// Самые частые отказы Docker человек может исправить сам: порт и папка.
fn explain(e: bollard::errors::Error, s: &Stack, p: &Spec) -> Trouble {
    let text = e.to_string();
    if text.contains("port is already allocated") || text.contains("address already in use") {
        return Trouble::PortTaken(s.port);
    }
    if text.contains("bind source path does not exist") || text.contains("mounts denied") || text.contains("is not shared") {
        return Trouble::Folder(p.folders.first().map(|(f, ..)| f.clone()).unwrap_or_default());
    }
    Trouble::Docker(e)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stack::Install;

    /// Полный круг на настоящем Docker с тем, что уже есть на компьютере: `cargo test -p dalyhub-docker -- --ignored`.
    #[tokio::test]
    #[ignore = "нужен Docker"]
    async fn install_update_roll_back_and_leave() {
        let docker = Engine::connect(None, None, None).await.unwrap();
        let dir = tempfile::tempdir_in(std::env::var("HOME").unwrap()).unwrap();
        let i: Install = serde_json::from_value(serde_json::json!({
            "kind": "dalycinema", "slug": "hubtest", "publicUrl": "http://localhost:18599", "mediaDir": dir.path().join("кино"), "port": 18599
        }))
        .unwrap();
        let env = vec![("POSTGRES_PASSWORD".to_string(), "test".to_string())];
        let mut s = Stack::new(&i, &env).unwrap();
        // Вместо кинотеатра — веб-сервер, который просто отвечает
        s.parts[0].image = "postgres:18-alpine".into();
        s.parts[1].image = "caddy:2-alpine".into();
        s.parts[1].user = None;
        s.parts[1].command = ["caddy", "respond", "--listen", ":8500", "ok"].map(String::from).to_vec();
        let clean = async || {
            docker.uninstall(&s).await.unwrap();
            for v in ["db", "data"] {
                let _ =
                    docker.docker.remove_volume(&format!("daly-hubtest-{v}"), None::<bollard::query_parameters::RemoveVolumeOptions>).await;
            }
        };
        clean().await;
        let mut steps = Vec::new();
        docker.install(&s, |x| steps.push(x)).await.unwrap();
        assert_eq!(steps, [Step::Download, Step::Restart, Step::Check]);
        assert!(dir.path().join("кино").is_dir());
        assert!(matches!(docker.install(&s, |_| {}).await, Err(Trouble::Exists)));

        // Порт занят: после отказа не остаётся ничего, что помешало бы попробовать снова
        let mut second: Stack = Stack::new(&Install { slug: "hubtest2".into(), ..i.clone() }, &env).unwrap();
        second.parts.clone_from(&s.parts);
        assert!(matches!(docker.install(&second, |_| {}).await, Err(Trouble::PortTaken(18599))));
        assert!(docker.inspect("daly-hubtest2-app").await.unwrap().is_none());
        second.port = 18600;
        docker.install(&second, |_| {}).await.unwrap();
        docker.uninstall(&second).await.unwrap();
        for v in ["db", "data"] {
            let _ =
                docker.docker.remove_volume(&format!("daly-hubtest2-{v}"), None::<bollard::query_parameters::RemoveVolumeOptions>).await;
        }

        let sql = async |q: &str| {
            let mut out = Vec::new();
            docker.exec(&s, &["psql", "-h", "127.0.0.1", "-U", "dalycinema", "-tAc", q], None, &mut out).await.unwrap();
            String::from_utf8(out).unwrap().trim().to_string()
        };
        sql("CREATE TABLE films (name text)").await;
        sql("INSERT INTO films VALUES ('Станция Сайто')").await;
        let status = docker.status(&s).await.unwrap();
        assert!(status.parts.iter().all(|p| p.running) && status.memory_bytes > 0, "{status:?}");

        let dump = dir.path().join("копия.dump");
        docker.update(&s, &dump, |_| {}).await.unwrap();
        assert!(std::fs::metadata(&dump).unwrap().len() > 0);

        // Новая версия не поднимается: возвращаются и прежний контейнер, и прежняя база
        let mut broken = s.clone();
        broken.parts[1].command = vec!["caddy".into(), "нет такой команды".into()];
        assert!(matches!(docker.update(&broken, &dump, |_| {}).await, Err(Trouble::Unhealthy { .. })));
        assert_eq!(sql("SELECT name FROM films").await, "Станция Сайто");
        assert!(docker.status(&s).await.unwrap().parts.iter().all(|p| p.running));

        clean().await;
    }
}
