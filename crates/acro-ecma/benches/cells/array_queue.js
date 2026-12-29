function run(){const q=[];let s=0;for(let i=0;i<2000;i++)q.push(i);for(let i=0;i<60000;i++){q.push(i);s+=q.shift();}return s;}run()
