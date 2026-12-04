type: fixed
by: @jo
pr: #418

Times in the activity feed were shown in UTC instead of the viewer's own time zone. They now use the time zone set in the viewer's profile, falling back to the browser setting.
