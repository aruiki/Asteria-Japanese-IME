// 画面の色(docs/adr/0140)。Windows の明るい・暗いに合わせ、ハイコントラストでは Windows の配色だけを使う。
using System;
using System.Windows;
using System.Windows.Media;
using Microsoft.Win32;

namespace Asteria.Setup
{
    internal static class SetupTheme
    {
        /// <summary>Windows の「アプリ モード」が明るいか(読めなければ明るいとみなす)。</summary>
        public static bool WindowsIsLight()
        {
            try
            {
                using (var key = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"))
                    return !(key?.GetValue("AppsUseLightTheme") is int value) || value != 0;
            }
            catch (Exception)
            {
                return true;
            }
        }

        public static void Apply(ResourceDictionary to, bool light, bool highContrast)
        {
            if (highContrast)
            {
                to["Window"] = SystemColors.WindowBrush;
                to["Edge"] = to["ButtonEdge"] = to["MarkEdge"] = SystemColors.WindowTextBrush;
                to["ButtonEdgeWidth"] = new Thickness(1);
                to["Ink"] = to["Sub"] = to["Bad"] = SystemColors.WindowTextBrush;
                to["Fill"] = SystemColors.WindowBrush;
                to["FillHover"] = SystemColors.WindowBrush;
                to["Accent"] = to["GoFill"] = to["BarFill"] = SystemColors.HighlightBrush;
                to["GoInk"] = SystemColors.HighlightTextBrush;
                to["ShadowOpacity"] = 0.0;
                return;
            }
            to["Window"] = Solid(light ? "#FFFFFF" : "#1E1E20");
            to["Edge"] = Solid(light ? "#21000000" : "#29FFFFFF");
            to["MarkEdge"] = Solid(light ? "#00FFFFFF" : "#1FFFFFFF");
            to["ButtonEdge"] = Brushes.Transparent;
            to["ButtonEdgeWidth"] = new Thickness(0);
            to["Ink"] = Solid(light ? "#1D1D1F" : "#F5F5F7");
            to["Sub"] = Solid(light ? "#636368" : "#A1A1A6");
            to["Bad"] = Solid(light ? "#C40014" : "#FF9A94");
            to["Fill"] = Solid(light ? "#E8E8ED" : "#3A3A3C");
            to["FillHover"] = Solid(light ? "#DDDDE3" : "#48484A");
            to["Accent"] = Solid(light ? "#5856D6" : "#AAA8FF");
            to["GoInk"] = Brushes.White;
            to["ShadowOpacity"] = light ? 0.22 : 0.55;
            // 白い字が読める濃さの虹。ボタンより広く引いておき、指したときに少し流す(SetupWindow.xaml.cs)。
            to["GoFill"] = Rainbow(GoStart, GoEnd, BrushMappingMode.RelativeToBoundingBox,
                                   ("#0A6FE0", 0), ("#6A55E8", 0.38), ("#A83AD6", 0.7), ("#D9265C", 1));
            // 進み具合は、伸びた分だけ虹が見える。
            to["BarFill"] = Rainbow(new Point(0, 0), new Point(360, 0), BrushMappingMode.Absolute,
                                    ("#2997FF", 0), ("#8E7BFF", 0.38), ("#BF5AF2", 0.66), ("#FF375F", 1));
        }

        public static readonly Point GoStart = new Point(0, 0), GoEnd = new Point(1.8, 0);
        public static readonly Point GoHoverStart = new Point(-0.48, 0), GoHoverEnd = new Point(1.32, 0);

        private static SolidColorBrush Solid(string color)
        {
            var brush = new SolidColorBrush((Color)ColorConverter.ConvertFromString(color));
            brush.Freeze();
            return brush;
        }

        private static LinearGradientBrush Rainbow(Point start, Point end, BrushMappingMode mode, params (string color, double at)[] stops)
        {
            var brush = new LinearGradientBrush { StartPoint = start, EndPoint = end, MappingMode = mode };
            foreach (var (color, at) in stops) brush.GradientStops.Add(new GradientStop((Color)ColorConverter.ConvertFromString(color), at));
            brush.Freeze();
            return brush;
        }
    }
}
