using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;

namespace WinLaunch
{
    partial class MainWindow
    {
        private DrawerBoard GetDrawerForCanvas(object sender)
        {
            Canvas canvas = sender as Canvas;
            if (canvas == null)
                return null;
            if (canvas == LeftDrawerCanvas) return LeftDrawer;
            if (canvas == RightDrawerCanvas) return RightDrawer;
            if (canvas == TopDrawerCanvas) return TopDrawer;
            return null;
        }

        private SBItem GetDrawerItem(DrawerBoard drawer, MouseDevice mouse)
        {
            if (drawer == null)
                return null;

            var grid = drawer.VisibleGrid;
            int cell = grid.GetGridIndexFromPoint(mouse.GetPosition(drawer.Canvas));
            if (cell < 0) return null;
            var item = grid.GetItemFromIndex(cell, drawer.VisiblePages.CurrentPage);
            return item != null && item.IsMouseOver(mouse) ? item : null;
        }

        private void DrawerCanvas_MouseDown(object sender, MouseButtonEventArgs e)
        {
            DrawerBoard drawer = GetDrawerForCanvas(sender);
            if (drawer == null || !drawer.Expanded) return;
            if (drawer.FolderOpen && e.LeftButton == MouseButtonState.Pressed &&
                GetDrawerItem(drawer, e.MouseDevice) == null)
            {
                CloseDrawerFolder(drawer);
                e.Handled = true;
                return;
            }
            if (e.RightButton == MouseButtonState.Pressed)
            {
                SetDrawerAddTarget(drawer);
                MainContextMenu.PlacementTarget = sender as UIElement;
                MainContextMenu.IsOpen = true;
                e.Handled = true;
                return;
            }
            if (SBM == null || SBM.LockItems || SearchActive || e.LeftButton != MouseButtonState.Pressed)
                return;
            SBItem item = GetDrawerItem(drawer, e.MouseDevice);
            if (item == null || !drawer.Canvas.CaptureMouse()) return;

            DrawerDragSource = drawer;
            DrawerDragParentFolder = drawer.FolderOpen ? drawer.ActiveFolder : null;
            DrawerDragItem = item;
            DrawerDragOffset = e.GetPosition(item.ContentRef);
            DrawerDragStartPoint = e.GetPosition(this);
            DrawerDragActive = false;
            e.Handled = true;
        }

        private void MoveDrawerItem(MouseEventArgs e)
        {
            if (DrawerDragItem == null || e.LeftButton != MouseButtonState.Pressed)
                return;

            Point windowPoint = e.GetPosition(this);
            if (!DrawerDragActive)
            {
                Point down = DrawerDragStartPoint;
                if (Math.Abs(windowPoint.X - down.X) < 10 && Math.Abs(windowPoint.Y - down.Y) < 10)
                    return;
                DrawerDragActive = true;
                DrawerDragItem.ZIndex = 100;
                DrawerDragItem.Opacity = 0.7;
                DrawerDragItem.ContentRef.IsHitTestVisible = false;

                DrawerDragSource.Canvas.Children.Remove(DrawerDragItem.ContentRef);
                DrawerDragOverlay.Children.Add(DrawerDragItem.ContentRef);
            }

            Canvas.SetLeft(DrawerDragItem.ContentRef, windowPoint.X - DrawerDragOffset.X);
            Canvas.SetTop(DrawerDragItem.ContentRef, windowPoint.Y - DrawerDragOffset.Y);
            e.Handled = true;
        }

        private void OpenDrawerFolder(DrawerBoard drawer, SBItem folder)
        {
            if (drawer == null || folder == null || drawer.FolderOpen)
                return;

            drawer.FolderOpen = true;
            drawer.ActiveFolder = folder;
            drawer.FolderGrid.IC = folder.IC;
            DrawerBoard.Pack(folder.IC, drawer.Columns * drawer.Rows);
            drawer.VisiblePages.ResetPage(0, drawer.FolderGrid.GetUsedPages());
            drawer.RemoveVisualItems();
            drawer.AddVisualItems();
        }

        private void CloseDrawerFolder(DrawerBoard drawer)
        {
            if (!drawer.FolderOpen) return;
            DrawerBoard.Pack(drawer.ActiveFolder.IC, int.MaxValue);
            drawer.ActiveFolder.UpdateFolderIcon();
            drawer.FolderOpen = false;
            drawer.ActiveFolder = null;
            drawer.RemoveVisualItems();
            drawer.AddVisualItems();
        }

        private void DrawerCanvas_MouseWheel(object sender, MouseWheelEventArgs e)
        {
            DrawerBoard drawer = GetDrawerForCanvas(sender);
            if (drawer == null || drawer.VisiblePages.ScrollingLocked) return;
            if (e.Delta > 0) drawer.VisiblePages.FlipPageLeft();
            else if (e.Delta < 0) drawer.VisiblePages.FlipPageRight();
            e.Handled = true;
        }

        private void DrawerCanvas_LostMouseCapture(object sender, MouseEventArgs e)
        {
            if (sender == DrawerDragSource?.Canvas && !DrawerDragSource.Canvas.IsMouseCaptured)
                CancelDrawerDrag();
        }

        private void CancelDrawerDrag()
        {
            if (DrawerDragActive) FinishDrawerDrag(DrawerDragSource, DrawerDragItem);
            ClearDrawerDrag();
        }

        private void ClearDrawerDrag()
        {
            Canvas canvas = DrawerDragSource?.Canvas;
            DrawerDragItem = null;
            DrawerDragSource = null;
            DrawerDragParentFolder = null;
            DrawerDragActive = false;
            canvas?.ReleaseMouseCapture();
        }

        // Keep ownership in the main board until drop. A second presenter keeps
        // the dragged icon sharp above the frosted layer even on a quick exit.
        private void UpdateMainDragPreview()
        {
            SBItem item = SBM.Moving && openDrawer != null ? SBM.HoldItem : null;
            if (item != null && !IsPointInsideDrawer(openDrawer, Mouse.GetPosition(this))) item = null;
            if (MainDragPreview.Content != item) MainDragPreview.Content = item;
            if (item == null) return;
            Point position = MainCanvas.TranslatePoint(new Point(item.XPos, item.YPos), DrawerDragOverlay);
            Canvas.SetLeft(MainDragPreview, position.X);
            Canvas.SetTop(MainDragPreview, position.Y);
        }

        private void MainWindow_PreviewMouseMove(object sender, MouseEventArgs e)
        {
            if (Visibility != Visibility.Visible || LoadingAssets || FadingOut)
                return;

            Point point = e.GetPosition(this);
            HandleDrawerEdgeMove(point);
            if (DrawerDragItem != null) MoveDrawerItem(e);
        }

        private void MainWindow_PreviewMouseUp(object sender, MouseButtonEventArgs e)
        {
            if (e.ChangedButton != MouseButton.Left) return;
            if (SBM != null && SBM.Moving && !SBM.FolderOpen)
            {
                Point mainDropPoint = e.GetPosition(this);
                DrawerBoard drawerTarget = GetDrawerAtPoint(mainDropPoint);
                if (drawerTarget != null)
                {
                    SBItem movedItem = SBM.DetachMovingItemForExternalBoard();
                    if (movedItem != null)
                    {
                        DropIntoDrawer(drawerTarget, movedItem, mainDropPoint);
                        e.Handled = true;
                        return;
                    }
                }
            }

            if (DrawerDragItem == null) return;
            if (DrawerDragActive)
            {
                Point point = e.GetPosition(this);
                DrawerBoard target = GetDrawerAtPoint(point);
                if (target == DrawerDragSource)
                {
                    int cell = target.VisibleGrid.GetGridIndexFromPoint(TranslatePoint(point, target.Canvas));
                    if (cell >= 0)
                    {
                        target.VisibleGrid.MoveGridItem(DrawerDragItem, cell, target.VisiblePages.CurrentPage,
                            !target.FolderOpen && Settings.CurrentSettings.FreeItemPlacement);
                        NotifyDrawerItemsChanged();
                    }
                    FinishDrawerDrag(target, DrawerDragItem);
                }
                else if (target != null)
                    TransferDrawerItem(DrawerDragSource, target, DrawerDragItem, point);
                else if (new Rect(RenderSize).Contains(point))
                    TransferDrawerItemToMain(DrawerDragSource, DrawerDragItem, point);
                else
                    FinishDrawerDrag(DrawerDragSource, DrawerDragItem);
                ClearDrawerDrag();
            }
            else
            {
                var item = DrawerDragItem;
                var source = DrawerDragSource;
                ClearDrawerDrag();
                if (item.IsMouseOver(e.MouseDevice))
                {
                    if (item.IsFolder) OpenDrawerFolder(source, item);
                    else ItemActivated(item, EventArgs.Empty);
                }
            }
            e.Handled = true;
        }

        private DrawerBoard GetDrawerAtPoint(Point point)
        {
            return openDrawer != null && IsPointInsideDrawer(openDrawer, point) ? openDrawer : null;
        }

        private void FinishDrawerDrag(DrawerBoard source, SBItem item)
        {
            if (source == null || item == null)
                return;
            if (DrawerDragOverlay.Children.Contains(item.ContentRef))
                DrawerDragOverlay.Children.Remove(item.ContentRef);

            if (!source.Canvas.Children.Contains(item.ContentRef))
                source.Canvas.Children.Add(item.ContentRef);
            item.ContentRef.IsHitTestVisible = true;
            item.Opacity = 1.0;
            item.ZIndex = 0;
            source.Reflow();
        }

        private void TransferDrawerItem(DrawerBoard source, DrawerBoard target, SBItem item, Point windowPoint)
        {
            if (source == null || target == null || source == target || item == null)
            {
                FinishDrawerDrag(source, item);
                return;
            }

            RemoveDraggedItem(source, item);
            DropIntoDrawer(target, item, windowPoint);
        }

        private void RemoveDraggedItem(DrawerBoard source, SBItem item)
        {
            var grid = source.VisibleGrid;
            grid.IC.Items.Remove(item);
            grid.RemoveGridCell(item.GridIndex, item.Page, !source.FolderOpen && Settings.CurrentSettings.FreeItemPlacement);
            DrawerDragOverlay.Children.Remove(item.ContentRef);
            source.Reflow();
            DrawerDragParentFolder?.UpdateFolderIcon(true);
        }

        private void DropIntoDrawer(DrawerBoard target, SBItem item, Point windowPoint)
        {
            if (target.FolderOpen && item.IsFolder) CloseDrawerFolder(target);
            int cell = target.VisibleGrid.GetGridIndexFromPoint(TranslatePoint(windowPoint, target.Canvas));
            target.Insert(item, cell);
            target.ActiveFolder?.UpdateFolderIcon();
            NotifyDrawerItemsChanged();
        }

        private void TransferDrawerItemToMain(DrawerBoard source, SBItem item, Point windowPoint)
        {
            if (source == null || item == null)
                return;

            RemoveDraggedItem(source, item);
            item.ContentRef.IsHitTestVisible = true;
            item.Opacity = 1.0;

            Point mainPoint = this.TranslatePoint(windowPoint, MainCanvas);
            int index = SBM.GM.GetGridIndexFromPoint(mainPoint);
            SBM.AddExternalItemToMain(item, index);
            NotifyDrawerItemsChanged();
        }

        private void NotifyDrawerItemsChanged()
        {
            TriggerSaveItemsDelayed();
        }
    }
}
