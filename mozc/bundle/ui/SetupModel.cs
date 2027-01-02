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
        private bool _installed;
        private int _percent;
        private string _status = "準備中";
        private string _errorText = "";
        private bool _restartRequired;
        private LaunchAction _action = LaunchAction.Install;

        public event PropertyChangedEventHandler PropertyChanged;

        public SetupPage Page { get => _page; set => Set(ref _page, value); }
        public string Version { get => _version; set => Set(ref _version, value); }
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
        private string _errorTitle = "";
        /// <summary>失敗の画面の見出し。何が起きたかを短く書く。</summary>
        public string ErrorTitle { get => _errorTitle; set => Set(ref _errorTitle, value); }
        /// <summary>失敗の画面の、見出しの下。原因か、次にすること。</summary>
        public string ErrorText { get => _errorText; set => Set(ref _errorText, value); }
        public bool RestartRequired { get => _restartRequired; set { Set(ref _restartRequired, value); Notify(nameof(SuccessText)); } }
        public LaunchAction Action { get => _action; set { Set(ref _action, value); Notify(nameof(SuccessTitle)); Notify(nameof(SuccessText)); } }

        /// <summary>今していることの名前。見出しと状態に使う。</summary>
        public string ActionName => Action switch
        {
            LaunchAction.Uninstall => "アンインストール",
            LaunchAction.Repair => "修復",
            _ => "インストール",
        };

        public string SuccessTitle => Action == LaunchAction.Uninstall || Action == LaunchAction.Repair ? ActionName + "完了" : "完了";

        public string SuccessText => RestartRequired ? "再起動が必要"
            : Action == LaunchAction.Uninstall ? "" : "Windows キー + Space で切り替え";

        private void Set<T>(ref T field, T value, [CallerMemberName] string name = null)
        {
            if (Equals(field, value)) return;
            field = value;
            Notify(name);
        }

        private void Notify(string name) => PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));
    }
}
