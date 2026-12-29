function run(){let s=0;for(let i=0;i<50000;i++)s+=`<li id="${i}">${i*2} items</li>`.length;return s;}run()
