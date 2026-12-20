using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows;
using System.Windows.Forms;
using MessageBox = System.Windows.MessageBox;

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

        private volatile bool active = false;

        public bool Active
        {
            get { return active; }
            set
            {
                if (value == active)
                    return;

                active = value;
                if (value)
                    Begin();
                else
                    Stop();
            }
        }

        private void Begin()
        {
            Stop();
            stopRequested = false;
            CheckPositionThread = new Thread(new ThreadStart(CheckPositionLoop))
            {
                IsBackground = true
            };
            CheckPositionThread.Start();
        }

        private void Stop()
        {
            Thread thread = CheckPositionThread;
            CheckPositionThread = null;
            if (thread == null)
                return;

            stopRequested = true;
            if (thread != Thread.CurrentThread)
                thread.Join();
        }

        public int Size = 10;

        #endregion Public members

        #region public methods

        public HotCorner()
        {
        }

        ~HotCorner()
        {
            Stop();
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

        private volatile bool stopRequested;
        private Thread CheckPositionThread = null;

        private void CheckPositionLoop()
        {
            Corners previousCorner = Corners.None;
            long cornerEnteredAt = 0;
            bool activatedForEntry = false;
            var timer = Stopwatch.StartNew();
            System.Drawing.Point mousePos = new System.Drawing.Point();

            while (!stopRequested)
            {
                if (!GetCursorPos(ref mousePos))
                {
                    previousCorner = Corners.None;
                }
                else
                {
                    Corners corner = CheckCorners(mousePos.X, mousePos.Y);
                    if (corner != previousCorner)
                    {
                        previousCorner = corner;
                        cornerEnteredAt = timer.ElapsedMilliseconds;
                        activatedForEntry = false;

                        if (corner != Corners.None && delay <= 0.0)
                        {
                            CallActivated(corner);
                            activatedForEntry = true;
                        }
                    }
                    else if (corner != Corners.None && !activatedForEntry && delay > 0.0 &&
                        timer.ElapsedMilliseconds - cornerEnteredAt >= delay * 1000.0)
                    {
                        // Trigger once per entry; leaving and re-entering rearms the delay.
                        CallActivated(corner);
                        activatedForEntry = true;
                    }
                }

                if (!stopRequested)
                    Thread.Sleep(80);
            }
        }

        #endregion private methods
    }
}