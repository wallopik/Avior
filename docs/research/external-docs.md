# Исследование внешних API и документации

Дата: 2026-12-07. Для каждого пункта указано, что **подтверждено** (официальная документация или собственная проверка) и что **нужно проверить** до реализации. Поиск частично вернул неофициальные зеркала, это отмечено.

## 1. Good-база: Modrinth

Источник: [docs.modrinth.com / versionfromhash](https://docs.modrinth.com/api/operations/versionfromhash), [docs.modrinth.com/api](https://docs.modrinth.com/api/)

- ✅ `GET /version_file/{hash}`: хеш в hex, параметр `algorithm` = `sha1` или `sha512` (по умолчанию `sha1`), параметр `multiple`.
- ✅ Нужен уникально идентифицирующий `User-Agent` (желательно с контактом). Клиентские библиотечные UA повышают риск блокировки.
- ⚠️ Массовый `POST /version_files` по хешам найден только в исходниках стороннего клиента (`ferinth`), в официальной доке не нашёл. Там якобы только SHA-1. **Проверить вживую** до реализации.
- ⚠️ Лимит 300 запросов/мин на IP упоминается неофициальными зеркалами. **Проверить** по заголовку `X-Ratelimit-Limit`.

Вывод для архитектуры: запросы к Modrinth делает **облако**, не клиент (см. architecture/overview.md §Ключевые решения). Облако кеширует ответы по хешу (хеш файла неизменен), так что лимит не проблема.

## 2. Good-база: CurseForge

Источники: [docs.curseforge.com/rest-api](https://docs.curseforge.com/rest-api), сторонние клиенты (`furse`, `aternos/curseforge-api`, `cf-fingerprint`).

- ⚠️ Отпечаток это Murmur2 (вариант с seed 1, по данным стороннего клиента; для расчёта нормализуются байты файла), `POST /v1/fingerprints`, есть `/v1/fingerprints/fuzzy`. **Официальной страницы по эндпоинту я не нашёл**, формат запроса/ответа и нормализацию подтвердить по референсным реализациям (`furse::cf_fingerprint`).
- ✅ Нужен API-ключ (`x-api-key`). Ключ хранится только в облаке, в открытом клиенте его нет.
- Для Minecraft-модов основной охват даёт Modrinth, CurseForge нужен для остального.

## 3. Проверка подписи Authenticode

Источник: [WinVerifyTrust (Microsoft Learn)](https://learn.microsoft.com/en-us/windows/win32/api/wintrust/nf-wintrust-winverifytrust)

- ✅ Функция возвращает **Win32-код ошибки**, а не HRESULT-успех: проверять `== 0`, не `SUCCEEDED()`.
- ✅ В крейте `windows` есть модуль `Win32_Security_WinTrust` (проверено резолвом зависимостей, `windows 0.101.0`).
- Есть готовые Rust-обёртки (`codesign-verify`), но для минимума зависимостей пишем свою тонкую.

## 4. Таблица TCP, процессы, память

- ✅ `Win32_NetworkManagement_IpHelper` (`GetExtendedTcpTable`), `Win32_System_Diagnostics_ToolHelp`, `Win32_System_Memory` (`VirtualQueryEx`), `Win32_System_ProcessStatus`, `Win32_System_Threading` присутствуют в `windows 0.101.0` (проверено).
- ⚠️ Чтение командной строки чужого процесса (`--gameDir`, `-cp`, `-javaagent`) и стартового адреса потока требуют `NtQueryInformationProcess` / `NtQueryInformationThread`. Это недокументированные/полудокументированные функции ntdll, их нет как стабильного API. **Спайк**: проверить, что работает на Win10 22H2 и Win11 для процесса того же пользователя без админа, и описать в манифесте. Альтернатива для командной строки: WMI `Win32_Process.CommandLine`.
- ⚠️ Доступ к `javaw.exe` (handle с `PROCESS_VM_READ`) зависит от прав и от того, что этот процесс запущен тем же пользователем. Вынести в манифест как отдельный пункт «требуются права».

## 5. TPM

Источники: [go-attestation (pkg.go.dev)](https://pkg.go.dev/github.com/google/go-attestation/attest), [Tbsip_Submit_Command](https://learn.microsoft.com/windows/win32/api/tbs/nf-tbs-tbsip_submit_command), [tss-esapi-sys](https://docs.rs/crate/tss-esapi-sys/0.6.0-alpha.2)

- ✅ `go-attestation` на Windows использует PCP (Platform Crypto Provider) и TBS, проект сам пишет «under active development, expect API changes». Не официальный продукт Google. В Debian-трекере отмечена уязвимость в разборе TPM event log (до 0.6.0, исправлена в 0.6.x). Нас не касается, мы event log не используем.
- ✅ TBS: `Tbsip_Submit_Command` принимает контекст, locality (0), приоритет (low/normal/high). Некоторые команды Windows блокирует.
- ✅ Rust `tss-esapi` на Windows требует нативный `tss2-tcti-tbs` и DLL, это ломает «один exe».
- ✅ В `windows 0.101.0` есть `Win32_System_TpmBaseServices` (проверено).
- ✅ Rust-крейты (проверено по `cargo info` и исходникам): `tpm2-protocol` 1.2.5 и `tpm2` 0.2.0 содержат `ActivateCredential`/`Certify`, без транспорта; `tss-esapi` требует нативные DLL; `crumpet` 0.1.3 без `ActivateCredential`; `tpm-rs` 0.1.0 с репозиторием-заглушкой `github.com/example/tpm-rs`, использовать нельзя. Подробности в ADR-0001.
- ✅ PCP: по [обсуждению в go-attestation](https://github.com/google/go-attestation/issues/299) без админа читается публичный EK, сертификат EK (NV) требует админа. Админ принят (ADR-0002).
- ❓ Нужен спайк (см. ADR-0001, §Гейт): пропускает ли TBS нужные команды, TBS против PCP.

## 6. Воспроизводимая сборка Rust на Windows

Источники: [reproducible-builds.org/docs/rust](https://reproducible-builds.org/docs/rust/), [rustc: remap-source-paths](https://doc.rust-lang.org/rustc/remap-source-paths.html), [rb-general: Reproducible Builds on Windows](https://lists.reproducible-builds.org/pipermail/rb-general/2024-December/003592.html)

- ✅ `cargo build --release --locked`.
- ✅ `/Brepro` (linker) убирает таймстемпы в PE; задаётся через `-Clink-arg=/Brepro`.
- ✅ Для MSVC линкер пишет абсолютные пути в PDB независимо от `--remap-path-prefix`, поэтому дополнительно `/PDBALTPATH` или отказ от поставки PDB.
- ⚠️ В самом rustc остаются открытые FIXME по воспроизводимости на Windows. Единственная надёжная проверка это **двойная сборка из разных каталогов и сравнение SHA-256** в CI.

## 7. Подпись и attestation

Источники: [GitHub Docs: artifact attestations](https://docs.github.com/en/actions/concepts/security/artifact-attestations), [gh attestation verify](https://cli.github.com/manual/gh_attestation_verify), [SignPath for Open Source](https://about.signpath.io/product/open-source), [signpath.org/terms](https://signpath.org/terms)

- ✅ **Attestation** это подпись GitHub (через Sigstore) под утверждением «артефакт собран из этого коммита этого репозитория этим workflow». Игрок проверяет: `gh attestation verify <файл> --repo ОРГ/РЕПО`. Подтверждает происхождение, не безопасность.
- ✅ На планах Free/Pro/Team attestation доступна **только для публичных репозиториев** (для приватных нужен GitHub Enterprise Cloud). Для публичных используется публичный Sigstore.
- ✅ **SignPath Foundation (бесплатно) требует**: OSI-совместимую лицензию, публичный репозиторий, сборку в GitHub Actions из этого репозитория, MFA у всей команды, политику подписи с обязательной строкой атрибуции, ручное одобрение каждой подписи. Сертификат выдаётся на SignPath Foundation (издателем будет он). По одному из руководств нужен хотя бы один предыдущий релиз. **Условия проверить на актуальной странице заявки.**
- Решение: репозиторий публичный с первого дня ([ADR-0003](../adr/0003-public-repo-from-day-one.md)), поэтому оба механизма доступны сразу, а ограничения закрытого репо не применимы.
- Имя репо, имя exe и издатель подписи должны совпадать. С SignPath издателем будет SignPath Foundation, а не проект: это нужно учесть в тексте `README` и политики подписи.
- Для UAC (ADR-0002) подпись важнее, чем для обычной утилиты: у неподписанного exe окно подтверждения показывает «Неизвестный издатель».

## 8. Локальное окружение (проверено)

`rustc 1.100.0`, `cargo 1.100.0`, `go 1.27.4`, `git 2.56`, `gh 2.104`, `node 26`, `python 3.12`. `dotnet` SDK отсутствует. Windows 10 Pro 19045. Целевой таргет `x86_64-pc-windows-msvc` установлен.
