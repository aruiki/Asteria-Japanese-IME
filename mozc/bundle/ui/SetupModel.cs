// 画面に出す状態(XAML から結び付ける)。
using System;
using System.ComponentModel;
using System.Runtime.CompilerServices;
using WixToolset.BootstrapperApplicationApi;

namespace Asteria.Setup
{
    public sealed class SetupModel : INotifyPropertyChanged
    {
        private SetupPage _page = SetupPage.Loading;
        private string _version = "";
        private bool _withCuda;
        private bool _installed;
        private int _percent;
        private string _status = "準備しています";
        private string _errorText = "";
        private bool _restartRequired;
        private LaunchAction _action = LaunchAction.Install;

        public event PropertyChangedEventHandler PropertyChanged;

        public SetupPage Page { get => _page; set => Set(ref _page, value); }
        public string Version { get => _version; set => Set(ref _version, value); }
        public bool WithCuda { get => _withCuda; set { Set(ref _withCuda, value); Notify(nameof(DetectText)); } }
        public bool Installed { get => _installed; set => Set(ref _installed, value); }
        public int Percent { get => _percent; set => Set(ref _percent, value); }

        // 進み具合の元。受け取る分を 0〜80%、入れる分を 80〜100% に割り当てる。受け取るものがないときは、Burn の値をそのまま出す。
        public const int DownloadShare = 80;
        private int _downloadPercent = -1, _executePercent, _enginePercent;
        /// <summary>受け取った割合(0〜100)。受け取っていない間は -1。</summary>
        public int DownloadPercent { get => _downloadPercent; set { if (_downloadPercent < 0 && value >= 100) return; _downloadPercent = value; Advance(); Notify(nameof(DownloadPercent)); } }
        public int ExecutePercent { get => _executePercent; set { _executePercent = value; Advance(); } }
        public int EnginePercent { get => _enginePercent; set { _enginePercent = value; Advance(); } }

        private void Advance()
        {
            int now = _downloadPercent < 0 ? _enginePercent
                : (_downloadPercent * DownloadShare + (_downloadPercent < 100 ? 0 : _executePercent) * (100 - DownloadShare)) / 100;
            if (now > _percent) Percent = Math.Min(now, 100);  // 戻さない
        }
        public string Status { get => _status; set => Set(ref _status, value); }
        // 扱っているファイルの名前(コピー中など。なければ空)。
        private string _detail = "";
        public string Detail { get => _detail; set => Set(ref _detail, value); }
        public string ErrorText { get => _errorText; set => Set(ref _errorText, value); }
        public bool RestartRequired { get => _restartRequired; set => Set(ref _restartRequired, value); }
        public LaunchAction Action { get => _action; set { Set(ref _action, value); Notify(nameof(SuccessTitle)); Notify(nameof(SuccessText)); Notify(nameof(ProgressTitle)); } }

        public string DetectText => "NVIDIA の GPU 向けの高速化も入れます";

        // インストール中に入れ替えて出すヒント(使い方の小さな発見。説明しすぎない)。
        public static readonly string[] Tips =
        {
            "ライブ変換は、設定でオンにできます",
            "Tab を押すと、別の変換と、文の続きを作ります",
            "打った文章は、PC の外へ送りません",
            "覚えた言葉は、設定の「辞書」からいつでも消せます",
            "誤変換を見つけたら、設定画面から報告できます",
            "Windows キー + Space で、入力の切り替えができます",
            "英語と日本語を切り替えずに打つ MultiType は、設定でオンにできます",
        };

        public string ProgressTitle => Action == LaunchAction.Uninstall ? "アンインストールしています" : "インストールしています";

        public string SuccessTitle => Action switch
        {
            LaunchAction.Uninstall => "アンインストールが完了しました",
            LaunchAction.Repair => "修復が完了しました",
            _ => "インストールが完了しました",
        };

        public string SuccessText => Action == LaunchAction.Uninstall
            ? "ご利用ありがとうございました"
            : "Windows キー + Space で切り替えて使えます";

        private void Set<T>(ref T field, T value, [CallerMemberName] string name = null)
        {
            if (Equals(field, value)) return;
            field = value;
            Notify(name);
        }

        private void Notify(string name) => PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));
    }
}
