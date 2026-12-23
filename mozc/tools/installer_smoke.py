"""GitHubの使い捨てWindowsランナーで、MSIの導入・実入力・削除を確認する。

開発者の普段のIMEを変更しないため、GitHub Actions外では実行を拒否する。
既存のAsteria(旧名Kotori)があるランナーでも実行しない。結果とMSIログを出力先へ保存する。
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
import asteria_paths  # noqa: E402


def run(command, timeout=180):
    p = subprocess.run(command, capture_output=True, timeout=timeout)
    if p.returncode:
        raise RuntimeError(f"exit {p.returncode}: {command[0]}\n" +
                           p.stdout.decode("utf-8", "replace") +
                           p.stderr.decode("utf-8", "replace"))
    return p


def msi_property(msi, name):
    # MSI のファイルパスを /x に渡すと、Windows Installer が再び媒体を
    # 開こうとして時間がかかることがある。ProductCodeで削除する。
    # 製品名などの日本語を壊さないよう、UTF-8 で受け取る。
    script = ("[Console]::OutputEncoding=[Text.Encoding]::UTF8;"
              "$wi=New-Object -ComObject WindowsInstaller.Installer;"
              "$db=$wi.GetType().InvokeMember('OpenDatabase','InvokeMethod',$null,$wi,@('"
              + str(msi).replace("'", "''") + "',0));"
              "$v=$db.OpenView(\"SELECT Value FROM Property WHERE Property='"
              + name + "'\");$v.Execute();$r=$v.Fetch();$r.StringData(1)")
    p = subprocess.run(["powershell", "-NoProfile", "-Command", script],
                       capture_output=True, text=True, encoding="utf-8", check=True, timeout=30)
    value = p.stdout.strip()
    if not value:
        raise RuntimeError(f"MSIの{name}が空です")
    return value


def run_msi(arguments, log, ui=False):
    """ランナーが停止しても原因の手掛かりが残るようMSIの段階を逐次記録する。

    ui=True では利用者と同じ画面で動かす(画面の数を数える。docs/adr/0072)。オプションを
    付けないので、Restart Manager の扱いや再起動の確認は MSI 自身の設定に従う。
    """
    # CIのホストもTIPを読み込み得るため、Restart Managerにホスト終了を依頼しない。
    # 使用中ファイルの削除失敗・再起動要求は通常どおり結果に記録する。
    options = [] if ui else ["/qn", "/norestart", "MSIRESTARTMANAGERCONTROL=Disable"]
    process = subprocess.Popen(["msiexec", *arguments, *options, "/L*vx!", str(log)])
    start = time.monotonic()
    offset = 0
    try:
        while True:
            if log.exists():
                with log.open("r", encoding="utf-16", errors="replace") as stream:
                    stream.seek(offset)
                    for line in stream:
                        if any(key in line for key in ("Action start", "Action ended",
                                "RESTART MANAGER", "Restart", "Return value 3",
                                "MainEngineThread")):
                            print(line.rstrip(), flush=True)
                    offset = stream.tell()
            code = process.poll()
            if code is not None:
                return code
            # 画面つきでは利用者の操作(管理者の確認)を待つので打ち切らない。途中で止めると
            # 導入が中途半端に終わる(2026-10-24、30 分で止めて終了コードを取り損ねた)。
            if not ui and time.monotonic() - start > 300:
                raise subprocess.TimeoutExpired("msiexec", 300)
            time.sleep(1)
    finally:
        if process.poll() is None:
            process.terminate()
            process.wait(timeout=15)


def msi_dialogs(log):
    """画面つきの MSI のログから、表示された画面の名前を順に返す。"""
    names = []
    text = log.read_text(encoding="utf-16", errors="replace") if log.exists() else ""
    for line in text.splitlines():
        # 例: "Action 13:20:01: AsteriaInstallDlg. Dialog created"
        if line.rstrip().endswith("Dialog created"):
            names.append(line.rsplit(":", 1)[-1].strip().split(".")[0])
    return names


def stop_installed_processes(install):
    # この検証で導入したフォルダのプロセスだけ。開発PCではmainのguardが拒否する。
    script = "$root = [IO.Path]::GetFullPath($env:KOTORI_SMOKE_INSTALL) + '\\'; " + \
             "Get-Process | Where-Object { $_.Path -and $_.Path.StartsWith($root, [StringComparison]::OrdinalIgnoreCase) } | Stop-Process -Force"
    env = dict(os.environ, KOTORI_SMOKE_INSTALL=str(install))
    subprocess.run(["powershell", "-NoProfile", "-Command", script], env=env,
                   capture_output=True, timeout=30, check=True)


def verify_input(exe, cases, output):
    run([str(exe), "{2A1ADAE4-8061-4AC0-A7D4-713BF8DCB591}",
         "{455A87E7-275F-4582-92CB-6600917A436D}", str(cases), str(output), "3000"])
    error = Path(str(output) + ".error.txt")
    if error.exists():
        raise RuntimeError(error.read_text(encoding="utf-8-sig"))
    got = dict(line.split("\t", 1) for line in output.read_text(encoding="utf-8-sig").splitlines()
               if "\t" in line)
    if got.get("0") != "日本語" or got.get("1") != "東京":
        raise RuntimeError(f"実入力の結果が一致しません: {got}")
    return got


ACCEPTANCE_CHECKS = {
    "plain_preedit_space_commit", "richedit_preedit_space_commit",
    "candidate_down_page_roundtrip_commit", "cancel_and_resume",
    "backspace_and_continue", "f6_to_f10", "focus_between_ordinary_fields",
    "password_host_visible_behavior", "password_scope_ime_on_not_learned",
}


def validate_acceptance(report, install, password_learning=True):
    """空の結果・一部だけの成功・違うTIPを受け入れない。内部privacyの証明ではない。"""
    checks = report.get("checks", [])
    if (report.get("complete") is not True or report.get("native_tsf") is not True or
            report.get("error") or len(checks) != len(ACCEPTANCE_CHECKS) or
            {c.get("name") for c in checks} != ACCEPTANCE_CHECKS or
            any(c.get("passed") is not True for c in checks)):
        raise RuntimeError("実入力の追加検証が未完了: " + json.dumps(report, ensure_ascii=False))
    # IME の DLL は版ごとの名前(mozc_tip64-<版>.dll)のことがある(docs/adr/0072)。
    if not asteria_paths.is_tip_module(report.get("loaded_tip", "") or "-", install):
        raise RuntimeError("入力ホストが導入したTIPを読み込んでいません")
    if report.get("secure_field_internal_ai_or_learning_verified") is not False:
        raise RuntimeError("保護欄の内部AI/学習を、この表示試験で検証済みにしてはいけません")
    # IS_PASSWORD の欄で日本語入力をオンにしても使用量(学習)が増えないこと。AI の停止は別に確かめる。
    # 固定の旧 MSI(2026-10-19、使用量の記録より前)では確かめられないので、飛ばしたことだけを受け入れる。
    if password_learning:
        if report.get("password_scope_learning_verified") is not True:
            raise RuntimeError("IS_PASSWORD の欄で学習が止まることを確かめていません")
    elif (report.get("password_scope_learning_verified") is not False or
          report.get("password_scope_learning_skipped") is not True):
        raise RuntimeError("旧 MSI で IS_PASSWORD の学習の確認を飛ばした記録がありません")


def validate_duplicate_stress(report):
    stress = report.get("duplicate_stress", {})
    trials = stress.get("trials", [])
    expected = {(host, mode, delay) for host in ("EDIT", "RichEdit")
                for mode in ("space_enter", "enter", "down_enter", "focus")
                for delay in (0, 30, 250)}
    expected.update((host, mode, 0) for host in ("EDIT", "RichEdit")
                    for mode in ("click", "intentional_repeat"))
    actual = {(row.get("host"), row.get("mode"), row.get("space_to_action_ms", 0))
              for row in trials}
    if (stress.get("complete") is not True or len(trials) != len(expected) or
            actual != expected or any(row.get("passed") is not True for row in trials)):
        raise RuntimeError("二重入力の実TSF検査が未完了: " + json.dumps(stress, ensure_ascii=False))


def run_acceptance(compiler, source, install, out, duplicate_stress=False, password_learning=True):
    exe, output = out / "ImeAcceptance.exe", out / "acceptance.json"
    run([str(compiler), "/nologo", "/target:winexe", "/platform:x64", "/main:Acceptance",
         "/reference:System.Windows.Forms.dll", "/reference:System.Drawing.dll",
         "/reference:System.Web.Extensions.dll", "/out:" + str(exe),
         str(source), str(source.with_name("ImeAcceptance.cs")),
         str(source.with_name("ImeDuplicateStress.cs"))])
    arguments = [str(exe), str(install), str(output)]
    if duplicate_stress:
        arguments.append("--duplicate-stress")
    env = dict(os.environ)
    if not password_learning:
        env["KOTORI_ACCEPTANCE_SKIP_PASSWORD_LEARNING"] = "legacy-candidate"
    process = subprocess.run(arguments, capture_output=True, env=env,
                             timeout=360 if duplicate_stress else 180)
    if not output.is_file():
        raise RuntimeError(f"実入力レポートがありません: exit {process.returncode}")
    report = json.loads(output.read_text(encoding="utf-8"))
    validate_acceptance(report, install, password_learning)
    if duplicate_stress:
        validate_duplicate_stress(report)
    if process.returncode != 0:
        raise RuntimeError(f"実入力検証の終了コード: {process.returncode}")
    return report


def run_browser_duplicate_probe(compiler, source, install, out):
    exe = out / "BrowserDuplicateDriver.exe"
    run([str(compiler), "/nologo", "/target:exe", "/platform:x64", "/main:BrowserDuplicateDriver",
         "/reference:System.Windows.Forms.dll", "/reference:System.Drawing.dll",
         "/reference:System.Web.Extensions.dll", "/out:" + str(exe), str(source),
         str(source.with_name("ImeAcceptance.cs")), str(source.with_name("ImeDuplicateStress.cs")),
         str(source.with_name("BrowserDuplicateDriver.cs"))])
    destination = out / "browser-duplicate"
    run([sys.executable, "-X", "utf8", str(Path(__file__).with_name("browser_duplicate_probe.py")),
         "--driver", str(exe), "--install", str(install), "--out", str(destination)], timeout=300)
    report = json.loads((destination / "summary.json").read_text(encoding="utf-8"))
    if (report.get("complete") is not True or len(report.get("trials", [])) != 14 or
            any(row.get("passed") is not True for row in report["trials"])):
        raise RuntimeError("Edgeの二重入力試験が未完了")
    return report


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--msi", type=Path, required=True)
    ap.add_argument("--before", type=Path, help="本体の前に入れる MSI(AI のモデル、docs/adr/0098)")
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--acceptance", action="store_true", help="EDIT/RichEditの候補・取消・フォーカスを追加確認する")
    ap.add_argument("--duplicate-stress", action="store_true", help="確定/候補クリック/フォーカスの二重挿入を実TSFで検査する")
    ap.add_argument("--browser-duplicate-stress", action="store_true", help="Edgeのtextarea/contenteditableで実TSFの二重入力を検査する")
    ap.add_argument("--reinstall", action="store_true", help="削除後、同じMSIを再導入して入力する（再起動はしない）")
    ap.add_argument("--legacy-candidate", action="store_true",
                    help="使用量の記録より前の固定MSI。IS_PASSWORD の学習の確認だけを飛ばす")
    args = ap.parse_args()
    if (sys.platform != "win32" or os.environ.get("GITHUB_ACTIONS") != "true" or
            os.environ.get("KOTORI_DISPOSABLE_RUNNER") != "github-hosted"):
        raise RuntimeError("使い捨てのGitHub Actions Windowsランナーでのみ実行できます")
    program_files = Path(os.environ["ProgramFiles(x86)"])
    if (program_files / "Kotori").exists() or (program_files / "Asteria").exists():
        raise RuntimeError("既存のAsteria(またはKotori)があるので停止します")
    # 導入先は導入した後に決める。v3.0.0 以降は Asteria、それより前の版(固定の旧 MSI の検査)は Kotori。
    install = program_files / "Asteria"
    msi, out = args.msi.resolve(), args.out.resolve()
    if not msi.is_file():
        raise FileNotFoundError(msi)
    out.mkdir(parents=True, exist_ok=True)
    source = Path(__file__).resolve().parents[2] / "eval" / "imebench" / "ImeBench.cs"
    # __file__ は repo/mozc/tools。リポジトリ直下は parents[2]。
    with msi.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    result = {"msi": msi.name, "sha256": digest,
              "source_commit": os.environ.get("GITHUB_SHA"),
              "run_id": os.environ.get("GITHUB_RUN_ID"),
              "install": False, "input": False, "uninstall": False}
    errors = []
    result["product_code"] = msi_property(msi, "ProductCode")
    result["product_version"] = msi_property(msi, "ProductVersion")

    def checkpoint(stage):
        result["stage"] = stage
        result["errors"] = errors
        text = json.dumps(result, ensure_ascii=False, indent=2)
        (out / "result.json").write_text(text, encoding="utf-8")
        print(text, flush=True)

    attempted = False
    try:
        attempted = True
        checkpoint("installing")
        if args.before:
            code = run_msi(["/i", str(args.before.resolve())], out / "install-before.log")
            if code != 0:
                raise RuntimeError(f"{args.before.name} の導入の終了コード: {code}")
        code = run_msi(["/i", str(msi)], out / "install.log")
        result["install_exit"] = code
        if code != 0:
            raise RuntimeError(f"導入の終了コード: {code}（3010は再起動が必要）")
        install = asteria_paths.install_dir()
        installed = {"mozc_server.exe": install / "mozc_server.exe",
                     "mozc_renderer.exe": install / "mozc_renderer.exe",
                     "mozc_tip64.dll": asteria_paths.tip_path(install)}
        for name, path in installed.items():
            if not path.is_file():
                raise RuntimeError(f"導入後のファイルがありません: {name}")
        result["install"] = True
        result["installed_sha256"] = {
            name: hashlib.sha256(path.read_bytes()).hexdigest() for name, path in installed.items()
        }
        checkpoint("installed")
        exe = out / "ImeBench.exe"
        compiler = Path(os.environ["WINDIR"]) / "Microsoft.NET/Framework64/v4.0.30319/csc.exe"
        run([str(compiler), "/nologo", "/target:winexe", "/platform:x64",
             "/reference:System.Windows.Forms.dll", "/reference:System.Drawing.dll",
             "/out:" + str(exe), str(source)])
        cases = out / "input.tsv"
        cases.write_text("warm\tnihonngo\n0\tnihonngo\n1\ttoukyou\n", encoding="utf-8")
        output = out / "output.tsv"
        result["committed_text"] = verify_input(exe, cases, output)
        result["input"] = True
        checkpoint("input_verified")
        if args.acceptance or args.duplicate_stress:
            result["acceptance"] = run_acceptance(compiler, source, install, out, args.duplicate_stress,
                                                 not args.legacy_candidate)
            checkpoint("acceptance_verified")
        if args.browser_duplicate_stress:
            result["browser_duplicate"] = run_browser_duplicate_probe(compiler, source, install, out)
            checkpoint("browser_duplicate_verified")
        if args.reinstall:
            stop_installed_processes(install)
            code = run_msi(["/x", result["product_code"]], out / "before-reinstall-uninstall.log")
            result["before_reinstall_uninstall_exit"] = code
            result["before_reinstall_reboot_required"] = code == 3010
            if code not in (0, 3010) or asteria_paths.tip_path(install).exists():
                raise RuntimeError(f"再導入前の削除に失敗: {code}")
            checkpoint("reinstalling")
            code = run_msi(["/i", str(msi)], out / "reinstall.log")
            result["reinstall_exit"] = code
            if code != 0:
                raise RuntimeError(f"再導入の終了コード: {code}")
            for name, expected in result["installed_sha256"].items():
                path = asteria_paths.tip_path(install) if name == "mozc_tip64.dll" else install / name
                if hashlib.sha256(path.read_bytes()).hexdigest() != expected:
                    raise RuntimeError(f"再導入後のファイルが違います: {name}")
            result["reinstalled_committed_text"] = verify_input(exe, cases, out / "reinstalled-output.tsv")
            result["reinstall"] = True
            result["reinstall_scope"] = "same MSI, same boot; reboot recovery and previous-version upgrade are unverified"
            checkpoint("reinstall_verified")
    except Exception as exc:
        errors.append(str(exc))
    finally:
        if attempted:
            try:
                checkpoint("uninstalling")
                # この検証で入れたフォルダのプロセスだけを停止し、削除時のロックを外す。
                stop_installed_processes(install)
                code = run_msi(["/x", result["product_code"]], out / "uninstall.log")
                result["uninstall_exit"] = code
                result["reboot_required"] = code == 3010
                result["uninstall"] = code in (0, 3010) and not asteria_paths.tip_path(install).exists()
                if not result["uninstall"]:
                    errors.append("アンインストールの完了を確認できません")
            except Exception as exc:
                errors.append("削除確認: " + str(exc))
        checkpoint("finished")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
