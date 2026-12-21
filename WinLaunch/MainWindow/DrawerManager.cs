using System;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;

namespace WinLaunch
{
    partial class MainWindow
    {
        private DrawerBoard LeftDrawer;
        private DrawerBoard RightDrawer;
        private DrawerBoard TopDrawer;
        private DrawerBoard openDrawer;
        private DrawerBoard hoverCandidate;
        private long hoverStarted;
        private long? outsideSince;
        private DrawerBoard ResizingDrawer;
        private DrawerBoard DrawerAddTarget;
        private Point ResizeStartPoint;
        private double ResizeStartSize;
        private bool DrawerDragActive;
        private SBItem DrawerDragItem;
        private DrawerBoard DrawerDragSource;
        private SBItem DrawerDragParentFolder;
        private Point DrawerDragOffset;
        private Point DrawerDragStartPoint;

        private void InitDrawerBoards()
        {
            LeftDrawer = new DrawerBoard(DrawerSide.Left, LeftDrawerCanvas, LeftDrawerShell, LeftFrost);
            RightDrawer = new DrawerBoard(DrawerSide.Right, RightDrawerCanvas, RightDrawerShell, RightFrost);
            TopDrawer = new DrawerBoard(DrawerSide.Top, TopDrawerCanvas, TopDrawerShell, TopFrost);
            MouseLeave += (sender, args) => hoverCandidate = null;

            foreach (var drawer in AllDrawers())
                drawer.Canvas.LostMouseCapture += DrawerCanvas_LostMouseCapture;
            ApplyDrawerSettings();
        }

        private void ApplyDrawerSettings()
        {
            CloseAllDrawersInstant();
            ConfigureDrawer(LeftDrawer, Settings.CurrentSettings.LeftDrawerColumns, Settings.CurrentSettings.LeftDrawerRows,
                Settings.CurrentSettings.LeftDrawerWidth, Settings.CurrentSettings.LeftDrawerIconSize);
            ConfigureDrawer(RightDrawer, Settings.CurrentSettings.RightDrawerColumns, Settings.CurrentSettings.RightDrawerRows,
                Settings.CurrentSettings.RightDrawerWidth, Settings.CurrentSettings.RightDrawerIconSize);
            ConfigureDrawer(TopDrawer, Settings.CurrentSettings.TopDrawerColumns, Settings.CurrentSettings.TopDrawerRows,
                Settings.CurrentSettings.TopDrawerHeight, Settings.CurrentSettings.TopDrawerIconSize);
        }

        private void ConfigureDrawer(DrawerBoard drawer, int columns, int rows, double size, double iconSize)
        {
            CloseDrawerFolder(drawer);
            columns = Math.Max(1, Math.Min(24, columns));
            rows = Math.Max(1, Math.Min(16, rows));
            if (drawer.Items.Items.Count > 0 && (drawer.Columns != columns || drawer.Rows != rows))
            {
                DrawerBoard.Pack(drawer.Items, columns * rows);
                TriggerSaveItemsDelayed();
            }
            drawer.Columns = columns;
            drawer.Rows = rows;
            drawer.Size = Math.Max(140, size);
            drawer.IconSize = Math.Max(0.5, iconSize);
            drawer.Enabled = Settings.CurrentSettings.DrawersEnabled;
            foreach (var item in drawer.Items.Items) item.IconSizeOverride = double.NaN;
            LayoutDrawer(drawer);
        }

        private IEnumerable<DrawerBoard> AllDrawers()
        {
            if (LeftDrawer != null) yield return LeftDrawer;
            if (RightDrawer != null) yield return RightDrawer;
            if (TopDrawer != null) yield return TopDrawer;
        }

        private void LayoutDrawer(DrawerBoard drawer)
        {
            if (drawer == null)
                return;

            double width = ActualWidth > 0 ? ActualWidth : Width;
            double height = ActualHeight > 0 ? ActualHeight : Height;
            if (width <= 0 || height <= 0)
                return;

            var settings = Settings.CurrentSettings;
            drawer.SetLayout(width, height, Math.Max(20, settings.DrawerCornerExclusion), settings.DrawerTriggerSize);
            drawer.Shell.Visibility = drawer.Enabled ? Visibility.Visible : Visibility.Collapsed;
            drawer.Reflow();

            ApplyDrawerTransform(drawer);
        }

        private void ApplyDrawerTransform(DrawerBoard drawer)
        {
            drawer.ApplyReveal(DrawerBackdrop, Math.Max(2, Math.Min(14, Settings.CurrentSettings.DrawerPeekSize)));
        }

        private bool CanTriggerDrawers()
        {
            return IsVisible && IsEnabled && !IsHidden && (IsActive || Settings.CurrentSettings.DeskMode)
                && Settings.CurrentSettings.DrawersEnabled && ActivatorsEnabled && !LoadingAssets && !FadingOut
                && !SearchActive && !extensionBarVisible && !MainContextMenu.IsOpen && ResizingDrawer == null
                && SBM != null && !SBM.SearchMode && !SBM.LockItems && !SBM.FolderOpen && !SBM.SP.Scrolling;
        }

        private bool IsDrawerTriggerPoint(Point point, out DrawerBoard drawer)
        {
            drawer = null;
            if (!CanTriggerDrawers()) return false;
            foreach (DrawerBoard board in AllDrawers())
            {
                if (board.Enabled && board.TriggerBounds.Contains(point))
                {
                    drawer = board;
                    return true;
                }
            }
            return false;
        }

        // Only a movement within the launchpad can arm a drawer. Rendering
        // validates the candidate but never opens one just because we appeared.
        private void HandleDrawerEdgeMove(Point point)
        {
            IsDrawerTriggerPoint(point, out DrawerBoard candidate);
            if (candidate == hoverCandidate) return;
            hoverCandidate = candidate;
            hoverStarted = AnimationHelper.Time.ElapsedMilliseconds;
        }

        private void ShowDrawer(DrawerBoard next)
        {
            if (openDrawer == next) return;
            if (openDrawer != null)
            {
                openDrawer.Expanded = false;
                openDrawer.Shell.IsHitTestVisible = false;
                openDrawer.RevealAnimation.ValueTo = 0;
            }
            openDrawer = next;
            outsideSince = null;
            if (next != null)
            {
                next.Expanded = true;
                next.RevealAnimation.ValueTo = 1;
            }
        }

        private bool IsPointInsideDrawer(DrawerBoard drawer, Point point)
        {
            return drawer.Contains(point, this);
        }

        private void UpdateDrawerHover(Point point, bool overWindow, long now)
        {
            // Recheck even if the cursor stopped moving, crossed a monitor
            // boundary, or left before the sliding shell received MouseEnter.
            if (hoverCandidate != null)
            {
                if (!overWindow || !IsDrawerTriggerPoint(point, out DrawerBoard edge) || edge != hoverCandidate)
                    hoverCandidate = null;
                else if (now - hoverStarted >= Settings.CurrentSettings.DrawerOpenDelay * 1000)
                    ShowDrawer(edge);
            }

            if (openDrawer == null) return;
            bool busy = ResizingDrawer != null || DrawerDragItem != null || MainContextMenu.IsOpen
                || (SBM.Moving && Mouse.LeftButton == MouseButtonState.Pressed);
            bool inside = overWindow && (openDrawer.TriggerBounds.Contains(point) ||
                IsPointInsideDrawer(openDrawer, point) ||
                (!openDrawer.RevealAnimation.animation_done && openDrawer.OpenBounds.Contains(point)));
            if (busy || (inside && CanTriggerDrawers()))
            {
                outsideSince = null;
                return;
            }

            // Moving around outside must not keep restarting the close delay.
            if (!outsideSince.HasValue) outsideSince = now;
            if (now - outsideSince.Value >= Settings.CurrentSettings.DrawerCloseDelay * 1000)
                ShowDrawer(null);
        }

        private void StepDrawers()
        {
            if (LeftDrawer == null) return;
            if (DrawerDragItem != null && Mouse.LeftButton == MouseButtonState.Released) CancelDrawerDrag();
            UpdateMainDragPreview();
            if (hoverCandidate != null || openDrawer != null)
                UpdateDrawerHover(Mouse.GetPosition(this), IsMouseOver, AnimationHelper.Time.ElapsedMilliseconds);
            foreach (DrawerBoard drawer in AllDrawers())
            {
                if (!drawer.RevealAnimation.Step())
                    ApplyDrawerTransform(drawer);
            }
        }

        private DrawerBoard GetDrawerFromTag(object tag)
        {
            string side = tag as string;
            if (side == "Left") return LeftDrawer;
            if (side == "Right") return RightDrawer;
            if (side == "Top") return TopDrawer;
            return null;
        }

        private void DrawerResize_MouseLeftButtonDown(object sender, MouseButtonEventArgs e)
        {
            FrameworkElement handle = sender as FrameworkElement;
            DrawerBoard drawer = GetDrawerFromTag(handle?.Tag);
            if (drawer == null || !drawer.Expanded || !handle.CaptureMouse()) return;
            ResizingDrawer = drawer;
            hoverCandidate = null;
            ResizeStartPoint = e.GetPosition(this);
            ResizeStartSize = drawer.Side == DrawerSide.Top ? drawer.Shell.Height : drawer.Shell.Width;
            e.Handled = true;
        }

        private void DrawerResize_MouseMove(object sender, MouseEventArgs e)
        {
            if (ResizingDrawer == null || e.LeftButton != MouseButtonState.Pressed)
                return;

            Point point = e.GetPosition(this);
            double delta = point.X - ResizeStartPoint.X;
            if (ResizingDrawer.Side == DrawerSide.Right)
                delta = -delta;
            if (ResizingDrawer.Side == DrawerSide.Top)
                delta = point.Y - ResizeStartPoint.Y;

            double max = ResizingDrawer.Side == DrawerSide.Top ? ActualHeight * 0.75 : ActualWidth * 0.75;
            ResizingDrawer.Size = Math.Max(140, Math.Min(max, ResizeStartSize + delta));
            LayoutDrawer(ResizingDrawer);
            e.Handled = true;
        }

        private void DrawerResize_MouseLeftButtonUp(object sender, MouseButtonEventArgs e)
        {
            if (ResizingDrawer == null)
                return;
            ((FrameworkElement)sender).ReleaseMouseCapture();
            e.Handled = true;
        }

        private void DrawerResize_LostMouseCapture(object sender, MouseEventArgs e)
        {
            if (ResizingDrawer == null) return;
            ResizingDrawer = null;
            SaveDrawerSettings();
        }

        private void SaveDrawerSettings()
        {
            if (LeftDrawer == null)
                return;
            Settings.CurrentSettings.LeftDrawerWidth = LeftDrawer.Size;
            Settings.CurrentSettings.RightDrawerWidth = RightDrawer.Size;
            Settings.CurrentSettings.TopDrawerHeight = TopDrawer.Size;

            Settings.SaveSettings(Settings.CurrentSettings);
        }

        private void UpdateDrawerLayout()
        {
            foreach (DrawerBoard drawer in AllDrawers())
            {
                if (drawer.FolderOpen)
                    CloseDrawerFolder(drawer);
                LayoutDrawer(drawer);
            }
        }

        public DrawerBoard GetActiveDrawerTarget()
        {
            return DrawerAddTarget;
        }

        public DrawerBoard FindDrawerContainingItem(SBItem item)
        {
            if (item == null)
                return null;
            foreach (DrawerBoard drawer in AllDrawers())
            {
                if (drawer.Items.Items.Contains(item))
                    return drawer;
                foreach (SBItem parent in drawer.Items.Items)
                {
                    if (parent.IsFolder && parent.IC.Items.Contains(item))
                        return drawer;
                }
            }
            return null;
        }

        public bool RemoveItemFromDrawer(SBItem item)
        {
            DrawerBoard drawer = FindDrawerContainingItem(item);
            if (drawer == null)
                return false;

            if (drawer.FolderOpen && drawer.ActiveFolder == item)
                CloseDrawerFolder(drawer);

            bool removed = drawer.Items.Items.Remove(item);
            if (!removed)
            {
                foreach (SBItem parent in drawer.Items.Items)
                {
                    if (parent.IsFolder && parent.IC.Items.Remove(item))
                    {
                        parent.UpdateFolderIcon(true);
                        removed = true;
                        break;
                    }
                }
            }

            if (removed)
            {
                if (drawer.Canvas.Children.Contains(item.ContentRef))
                    drawer.Canvas.Children.Remove(item.ContentRef);
                drawer.Reflow();
                TriggerSaveItemsDelayed();
            }
            return removed;
        }

        public void SetDrawerAddTarget(DrawerBoard drawer)
        {
            DrawerAddTarget = drawer;
        }

        public void AddFileToDrawer(SBItem item, DrawerBoard drawer)
        {
            if (item == null || drawer == null) return;
            drawer.Insert(item, -1);
            drawer.ActiveFolder?.UpdateFolderIcon();
            TriggerSaveItemsDelayed();
        }

        private void CloseAllDrawersInstant()
        {
            CancelDrawerDrag();
            hoverCandidate = null;
            ShowDrawer(null);
            MainDragPreview.Content = null;
            foreach (DrawerBoard drawer in AllDrawers())
            {
                drawer.RevealAnimation.Value = 0;
                ApplyDrawerTransform(drawer);
            }
        }

        private void StepDrawerItems(DrawerBoard drawer)
        {
            if (drawer == null || !drawer.Enabled || (!drawer.Expanded && drawer.RevealAnimation.animation_done))
                return;

            drawer.VisiblePages.StepPageAnimation();
            double offset = drawer.VisiblePages.GetTotalXOffset();
            foreach (SBItem item in drawer.VisibleGrid.IC.Items)
            {
                if (DrawerDragActive && item == DrawerDragItem)
                    continue;
                item.SetOffsetPosition(offset, 0);
                item.StepPosition();
                item.ApplyPosition();
            }
        }
    }
}
