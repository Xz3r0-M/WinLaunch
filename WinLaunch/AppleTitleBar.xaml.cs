using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;

namespace WinLaunch
{
    public partial class AppleTitleBar : UserControl
    {
        public AppleTitleBar()
        {
            InitializeComponent();
        }

        private Window OwnerWindow => Window.GetWindow(this);

        public void SetCloseEnabled(bool enabled)
        {
            CloseButton.IsEnabled = enabled;
        }

        private void DragArea_MouseLeftButtonDown(object sender, MouseButtonEventArgs e)
        {
            if (OwnerWindow == null) return;

            // A double click is intentionally treated the same as a normal drag.
            // These utility windows must never maximize from the title bar.
            OwnerWindow.DragMove();
        }

        private void CloseButton_Click(object sender, RoutedEventArgs e)
        {
            OwnerWindow?.Close();
        }

    }

    public static class RoundedClip
    {
        public static readonly DependencyProperty RadiusProperty =
            DependencyProperty.RegisterAttached(
                "Radius",
                typeof(double),
                typeof(RoundedClip),
                new FrameworkPropertyMetadata(0d, OnRadiusChanged));

        public static void SetRadius(DependencyObject element, double value)
        {
            element.SetValue(RadiusProperty, value);
        }

        public static double GetRadius(DependencyObject element)
        {
            return (double)element.GetValue(RadiusProperty);
        }

        private static void OnRadiusChanged(DependencyObject sender, DependencyPropertyChangedEventArgs e)
        {
            if (!(sender is FrameworkElement element)) return;

            element.SizeChanged -= UpdateClip;
            element.SizeChanged += UpdateClip;
            UpdateClip(element, null);
        }

        private static void UpdateClip(object sender, SizeChangedEventArgs e)
        {
            var element = (FrameworkElement)sender;
            double radius = GetRadius(element);
            element.Clip = new RectangleGeometry(
                new Rect(0, 0, element.ActualWidth, element.ActualHeight),
                radius,
                radius);
        }
    }
}
