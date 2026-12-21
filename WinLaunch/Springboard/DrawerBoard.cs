using System;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace WinLaunch
{
    public enum DrawerSide
    {
        Left,
        Right,
        Top
    }

    /// <summary>
    /// A self-contained icon board used by an edge drawer.  The main springboard
    /// remains the owner of the existing interaction state; drawer boards keep
    /// their own collection, grid and page state.
    /// </summary>
    public sealed class DrawerBoard
    {
        public DrawerSide Side { get; private set; }
        public ItemCollection Items { get; private set; }
        public GridManager Grid { get; private set; }
        public SpringPages Pages { get; private set; }
        public Canvas Canvas { get; private set; }
        public Border Shell { get; private set; }
        public TranslateTransform Transform { get; private set; }
        public AnimationHelper RevealAnimation { get; private set; }

        public double Size { get; set; }
        public double IconSize { get; set; }
        public int Columns { get; set; }
        public int Rows { get; set; }
        public bool Enabled { get; set; }

        public bool Expanded { get; set; }
        internal Rect OpenBounds { get; private set; }
        internal Rect TriggerBounds { get; private set; }
        private readonly Border frost;
        private readonly VisualBrush backdrop = new VisualBrush { ViewboxUnits = BrushMappingMode.Absolute, AutoLayoutContent = false };
        private readonly RectangleGeometry outline = new RectangleGeometry();
        public bool FolderOpen { get; set; }
        public SBItem ActiveFolder { get; set; }
        public GridManager FolderGrid { get; private set; }
        private readonly SpringPages folderPages = new SpringPages();
        internal SpringPages VisiblePages => FolderOpen ? folderPages : Pages;
        internal GridManager VisibleGrid => FolderOpen ? FolderGrid : Grid;

        public DrawerBoard(DrawerSide side, Canvas canvas, Border shell, Border frost)
        {
            Side = side;
            Canvas = canvas;
            Shell = shell;
            this.frost = frost;
            Shell.Clip = outline;
            outline.RadiusX = outline.RadiusY = shell.CornerRadius.TopLeft;
            Items = new ItemCollection();
            Grid = new GridManager { IC = Items, FillCells = true };
            FolderGrid = new GridManager { FillCells = true };
            Pages = new SpringPages();
            Transform = new TranslateTransform();
            Shell.RenderTransform = Transform;
            RevealAnimation = new AnimationHelper(0.0, 0.0) { duration = 220 };
            Enabled = true;
        }

        internal const double EdgeGap = 10;

        internal void SetLayout(double windowWidth, double windowHeight, double cornerGuard, double trigger)
        {
            bool top = Side == DrawerSide.Top;
            double span = top ? windowWidth : windowHeight;
            double depth = top ? windowHeight : windowWidth;
            // Match the visible strip to the hot zone, including on small displays.
            double inset = Math.Round(Math.Min(span * 0.23, Math.Max(cornerGuard, span * 0.10)));
            double extent = Math.Round(Math.Min(Math.Max(140, Size), depth * 0.75));
            double width = top ? windowWidth - 2 * inset : extent;
            double height = top ? extent : windowHeight - 2 * inset;
            double x = top ? inset : Side == DrawerSide.Left ? EdgeGap : windowWidth - width - EdgeGap;
            OpenBounds = new Rect(x, top ? EdgeGap : inset, width, height);
            trigger = Math.Max(EdgeGap, trigger);
            TriggerBounds = top ? new Rect(inset, 0, width, trigger)
                : new Rect(Side == DrawerSide.Left ? 0 : windowWidth - trigger, inset, trigger, height);
            Shell.Width = Canvas.Width = width;
            Shell.Height = Canvas.Height = height;
            outline.Rect = new Rect(0, 0, width, height);
            Grid.XItems = FolderGrid.XItems = Columns;
            Grid.YItems = FolderGrid.YItems = Rows;
            Grid.DisplayRect = FolderGrid.DisplayRect = new Rect(0, 0, width, height);
            Pages.DisplayRect = folderPages.DisplayRect = Grid.DisplayRect;
        }

        internal bool Contains(Point windowPoint, UIElement window)
        {
            return outline.FillContains(window.TranslatePoint(windowPoint, Shell));
        }

        internal void ApplyReveal(Visual source, double peek)
        {
            if (OpenBounds.Width <= 0 || OpenBounds.Height <= 0)
                return;

            double progress = RevealAnimation.Value;
            bool top = Side == DrawerSide.Top;
            double depth = top ? OpenBounds.Height : OpenBounds.Width;
            double distance = (depth + EdgeGap - peek) * (1 - progress);
            double shift = EdgeGap - distance;
            if (top) Transform.Y = shift;
            else Transform.X = Side == DrawerSide.Left ? shift : -shift;

            // Closed strips are decorative. In particular they must not capture
            // mouse input for a resize or a drag before the hover delay expires.
            Shell.IsHitTestVisible = Expanded;
            if (progress <= 0)
            {
                frost.Background = null;
                backdrop.Visual = null;
                return;
            }

            // Track the surface under the sliding panel. Overscan the blur kernel
            // to avoid a transparent fringe inside the rounded clip.
            Rect sample = OpenBounds;
            sample.Offset(top ? 0 : Side == DrawerSide.Left ? -distance : distance, top ? -distance : 0);
            sample.Inflate(-frost.Margin.Left, -frost.Margin.Top);
            backdrop.Viewbox = sample;
            if (backdrop.Visual != source)
            {
                backdrop.Visual = source;
                frost.Background = backdrop;
            }
        }

        public void AddVisualItems()
        {
            foreach (SBItem item in VisibleGrid.IC.Items)
                if (!Canvas.Children.Contains(item.ContentRef)) Canvas.Children.Add(item.ContentRef);
            Reflow();
        }

        public void RemoveVisualItems()
        {
            Canvas.Children.Clear();
        }

        // Only change slots when the grid shape changes, not while resizing a
        // panel. Sort by the old placement, not by the XML/insertion order.
        internal static void Pack(ItemCollection items, int capacity)
        {
            int slot = 0;
            foreach (var item in items.Items.OrderBy(i => i.Page).ThenBy(i => i.GridIndex).ToList())
            {
                item.Page = slot / capacity;
                item.GridIndex = slot++ % capacity;
            }
        }

        internal void Insert(SBItem item, int cell)
        {
            var grid = VisibleGrid;
            int page = VisiblePages.CurrentPage;
            if (cell < 0) grid.GetFirstFreeGridIndex(page, out page, out cell);
            item.GridIndex = grid.AddGridCell(cell, page, !FolderOpen && Settings.CurrentSettings.FreeItemPlacement);
            item.Page = page;
            item.SetDarkness(0);
            item.ClearOffsetPosition();
            item.ContentRef.IsHitTestVisible = true;
            item.Opacity = 1;
            item.ZIndex = 0;
            grid.IC.Items.Add(item);
            Canvas.Children.Add(item.ContentRef);
            VisiblePages.ResetPage(item.Page, grid.GetUsedPages());
            Reflow();
        }

        public void Reflow()
        {
            var grid = VisibleGrid;
            if (OpenBounds.Width <= 0 || OpenBounds.Height <= 0) return;
            if (grid.IC.Items.Any(i => i.GridIndex < 0 || i.GridIndex > grid.MaxGridIndex || i.Page < 0))
                Pack(grid.IC, Columns * Rows);
            var pages = VisiblePages;
            grid.CleanEmptyPages();
            pages.ResetPage(pages.CurrentPage, grid.GetUsedPages());
            double cellWidth = grid.DisplayRect.Width / Columns;
            double cellHeight = grid.DisplayRect.Height / Rows;
            // The shared template is 150 DIP tall, but small icons and labels
            // occupy only its upper part. Center the visible content instead.
            foreach (var item in grid.IC.Items)
            {
                bool label = item.IsFolder ? Settings.CurrentSettings.ShowFolderIconText : Settings.CurrentSettings.ShowItemIconText;
                label = label && cellWidth >= 44 && cellHeight >= 62;
                double fit = Math.Min(cellWidth - Math.Min(20, cellWidth * 0.25), cellHeight - (label ? 42 : 12)) / 70;
                double size = Math.Min(IconSize, Math.Max(0.1, fit));
                if (item.IconSizeOverride != size)
                {
                    item.IconSizeOverride = size;
                    item.UpdateIcon(false);
                }
                item.LabelWidth = label ? Math.Min(150, cellWidth - 12) : 0;
                var center = grid.GetPositionFromGridIndex(item.GridIndex, item.Page);
                // The template has a 150 DIP body, a 2 DIP selection border and 10 DIP above the icon.
                double halfWidth = item.ContentRef.ActualWidth > 0 ? item.ContentRef.ActualWidth / 2 : 77;
                var pos = new Point(center.X - halfWidth, center.Y - 12 - item.IconHeight / 2 - (label ? 10 : 0));
                item.SetOffsetPosition(pages.GetTotalXOffset(), 0);
                item.SetPositionImmediate(pos);
                item.ApplyPosition();
            }
        }
    }
}
