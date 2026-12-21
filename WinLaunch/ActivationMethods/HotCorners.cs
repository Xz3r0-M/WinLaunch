using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Windows.Threading;
using System.Windows.Forms;

namespace WinLaunch
{
    internal class HotCornerArgs : EventArgs
    {
        public HotCorner.Corners Corner { get; private set; }

        public HotCornerArgs(HotCorner.Corners Corner)
        {
            this.Corner = Corner;
        }
    }

    internal class HotCorner
    {
        #region Interop

        [DllImport("user32.dll")]
        private static extern bool GetCursorPos(ref System.Drawing.Point lpPoint);

        #endregion Interop

        #region private members

        private Corners ActiveCorners = Corners.TopLeft;
        private double delay = 0.0;

        #endregion private members

        #region Public members

        public enum Corners : int
        {
            None = 0,
            TopLeft = 1,
            TopRight = 2,
            BottomRight = 4,
            BottomLeft = 8
        };

        public event EventHandler<HotCornerArgs> Activated;

        private readonly DispatcherTimer timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(80) };
        private Corners previousCorner;
        private long cornerEnteredAt;
        private bool activatedForEntry;

        public bool Active
        {
            get => timer.IsEnabled;
            set
            {
                if (value == Active) return;
                previousCorner = Corners.None;
                timer.IsEnabled = value;
            }
        }

        public int Size = 10;

        #endregion Public members

        #region public methods

        public HotCorner()
        {
            // The window dispatcher also runs while hidden. No polling thread
            // needs to wait for the UI, or be joined during shutdown.
            timer.Tick += CheckPosition;
        }

        public void SetCorners(Corners corner)
        {
            ActiveCorners = corner;
        }

        public void SetDelay(double s)
        {
            delay = s;
        }

        #endregion public methods

        #region private methods

        private bool IsInRect(System.Drawing.Rectangle rect, int x, int y)
        {
            return rect.Contains(x, y);
        }

        private void CallActivated(Corners corner)
        {
            if (!Active)
                return;

            if (Activated != null)
            {
                Activated(this, new HotCornerArgs(corner));
            }
        }

        private Corners CheckCorners(int X, int Y)
        {
            foreach (var screen in Screen.AllScreens)
            {
                if ((int)(ActiveCorners & Corners.TopLeft) != 0)
                {
                    if (IsInRect(new System.Drawing.Rectangle(screen.Bounds.Left, screen.Bounds.Top, Size, Size), X, Y))
                        return Corners.TopLeft;
                }

                if ((int)(ActiveCorners & Corners.TopRight) != 0)
                {
                    if (IsInRect(new System.Drawing.Rectangle(screen.Bounds.Right - Size, screen.Bounds.Top, Size, Size), X, Y))
                        return Corners.TopRight;
                }

                if ((int)(ActiveCorners & Corners.BottomRight) != 0)
                {
                    if (IsInRect(new System.Drawing.Rectangle(screen.Bounds.Right - Size, screen.Bounds.Bottom - Size, Size, Size), X, Y))
                        return Corners.BottomRight;
                }

                if ((int)(ActiveCorners & Corners.BottomLeft) != 0)
                {
                    if (IsInRect(new System.Drawing.Rectangle(screen.Bounds.Left, screen.Bounds.Bottom - Size, Size, Size), X, Y))
                        return Corners.BottomLeft;
                }
            }

            return Corners.None;
        }

        private void CheckPosition(object sender, EventArgs e)
        {
            var position = new System.Drawing.Point();
            var corner = GetCursorPos(ref position) ? CheckCorners(position.X, position.Y) : Corners.None;
            long now = Stopwatch.GetTimestamp();
            if (corner != previousCorner)
            {
                previousCorner = corner;
                cornerEnteredAt = now;
                activatedForEntry = false;
            }
            if (corner != Corners.None && !activatedForEntry && now - cornerEnteredAt >= delay * Stopwatch.Frequency)
            {
                activatedForEntry = true;
                CallActivated(corner);
            }
        }

        #endregion private methods
    }
}